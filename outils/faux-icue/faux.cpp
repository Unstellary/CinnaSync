// Un faux iCUE, pour essayer CinnaSync sur un PC sans iCUE ni matériel Corsair.
// Compilé avec le vrai iCUESDK.h : si nos structures ne collent pas, l'essai rate.
// Tout ce que CinnaSync envoie est noté dans faux-icue.log, à côté de la DLL.
#include "iCUESDK/iCUESDK.h"
#include <windows.h>
#include <cstdio>
#include <cstring>
#include <map>
#include <mutex>
#include <string>
#include <thread>

struct Faux { CorsairDeviceType type; const char *id, *modele; int leds; bool horizontal; };
static const Faux APPAREILS[] = {
	{CDT_Keyboard, "id-k100", "K100 RGB", 174, true}, {CDT_Headset, "id-casque", "VIRTUOSO MAX WIRELESS", 6, true},
	{CDT_MemoryModule, "id-dom", "DOMINATOR PLATINUM RGB", 24, false}, {CDT_Cooler, "id-titan", "TITAN 360 RX RGB", 20, true},
	{CDT_Mousemat, "id-tapis", "MM700 RGB", 3, true},
};
static std::mutex verrou;
static std::map<std::string, std::map<unsigned, CorsairLedColor>> peint;
static std::map<int, int> sons = {{CDPI_MicEnabled, 1}, {CDPI_SidetoneEnabled, 0}, {CDPI_EqualizerPreset, 2}};
static CorsairSessionStateChangedHandler surEtat;
static CorsairEventHandler surEvenement;
static FILE *journal;

static void noter(const char *format, ...) {
	std::lock_guard<std::mutex> g(verrou);
	if (!journal) {
		char dossier[MAX_PATH]; HMODULE m;
		GetModuleHandleExA(6, (LPCSTR)&noter, &m); GetModuleFileNameA(m, dossier, MAX_PATH);
		strcpy(strrchr(dossier, '\\') + 1, "faux-icue.log");
		journal = _fsopen(dossier, "w", _SH_DENYNO);
	}
	va_list a; va_start(a, format); vfprintf(journal, format, a); va_end(a);
	fputc('\n', journal); fflush(journal);
}
static const Faux *trouver(const char *id) {
	for (auto &a : APPAREILS) if (!strcmp(a.id, id)) return &a;
	return nullptr;
}
static void changer(CorsairSessionState s) { CorsairSessionStateChanged c{s, {}}; surEtat(nullptr, &c); }
static void touche(int n, bool bas) {
	CorsairKeyEvent k{}; strcpy(k.deviceId, "id-k100"); k.keyId = (CorsairMacroKeyId)n; k.isPressed = bas;
	CorsairEvent e{}; e.id = CEI_KeyEvent; e.keyEvent = &k; surEvenement(nullptr, &e);
}

extern "C" {
CorsairError CorsairConnect(CorsairSessionStateChangedHandler h, void *) {
	surEtat = h; noter("connecter");
	std::thread([] { Sleep(100); changer(CSS_Connected); }).detach();
	return CE_Success;
}
CorsairError CorsairGetSessionDetails(CorsairSessionDetails *d) { *d = {{4, 0, 84}, {4, 0, 84}, {5, 46, 0}}; return CE_Success; }
CorsairError CorsairDisconnect() { noter("deconnecter"); surEvenement = nullptr; peint.clear(); return CE_Success; }
CorsairError CorsairGetDevices(const CorsairDeviceFilter *, int, CorsairDeviceInfo *d, int *n) {
	*n = 0;
	for (auto &a : APPAREILS) { CorsairDeviceInfo i{}; i.type = a.type; strcpy(i.id, a.id); strcpy(i.model, a.modele); i.ledCount = a.leds; d[(*n)++] = i; }
	return CE_Success;
}
CorsairError CorsairGetLedPositions(const CorsairDeviceId id, int, CorsairLedPosition *p, int *n) {
	auto a = trouver(id); *n = a->leds;
	for (int i = 0; i < a->leds; i++) p[i] = {0x10000u + i, a->horizontal ? (i % 22) * 19.0 : 0.0, a->horizontal ? (i / 22) * 19.0 : i * 5.0};
	return CE_Success;
}
CorsairError CorsairGetLedColors(const CorsairDeviceId id, int n, CorsairLedColor *c) {
	const char *sourd = getenv("FAUX_SOURD"); // accepte les couleurs de cet appareil sans les montrer
	static std::map<unsigned, CorsairLedColor> rien;
	auto &m = sourd && !strcmp(sourd, id) ? rien : peint[id]; // iCUE montre du vert partout ; CinnaSync passe par-dessus.
	for (int i = 0; i < n; i++) { auto f = m.find(c[i].id); unsigned luid = c[i].id; c[i] = f != m.end() && f->second.a ? f->second : CorsairLedColor{luid, 0, 200, 0, 255}; }
	return CE_Success;
}
CorsairError CorsairSetLedColors(const CorsairDeviceId id, int n, const CorsairLedColor *c) {
	int transparentes = 0;
	for (int i = 0; i < n; i++) { peint[id][c[i].id] = c[i]; transparentes += !c[i].a; }
	noter("peindre %s : %d LED dont %d a iCUE, premiere %02x%02x%02x derniere %02x%02x%02x", id, n, transparentes, c[0].r, c[0].g, c[0].b, c[n - 1].r, c[n - 1].g, c[n - 1].b);
	return CE_Success;
}
CorsairError CorsairGetDevicePropertyInfo(const CorsairDeviceId id, CorsairDevicePropertyId p, unsigned, CorsairDataType *t, unsigned *f) {
	auto a = trouver(id);
	if (a->type == CDT_Keyboard && p == CDPI_MacroKeyArray) { *t = CT_Int32_Array; *f = CPF_CanRead; return CE_Success; }
	if (a->type != CDT_Headset) return CE_InvalidArguments;
	if (p == CDPI_BatteryLevel) { *t = CT_Int32; *f = CPF_CanRead; return CE_Success; }
	if (!sons.count(p)) return CE_InvalidArguments;
	*t = p == CDPI_EqualizerPreset ? CT_Int32 : CT_Boolean; *f = CPF_CanRead | CPF_CanWrite;
	return CE_Success;
}
CorsairError CorsairReadDeviceProperty(const CorsairDeviceId, CorsairDevicePropertyId p, unsigned, CorsairProperty *v) {
	if (p == CDPI_MacroKeyArray) { v->type = CT_Int32_Array; v->value.int32_array = {new int[6]{1, 2, 3, 4, 5, 6}, 6}; }
	else if (p == CDPI_BatteryLevel) { v->type = CT_Int32; v->value.int32 = 63; }
	else if (p == CDPI_EqualizerPreset) { v->type = CT_Int32; v->value.int32 = sons[p]; }
	else { v->type = CT_Boolean; v->value.boolean = sons[p] != 0; }
	return CE_Success;
}
CorsairError CorsairWriteDeviceProperty(const CorsairDeviceId id, CorsairDevicePropertyId p, unsigned, const CorsairProperty *v) {
	sons[p] = v->type == CT_Boolean ? v->value.boolean : v->value.int32;
	noter("regler %s propriete %d type %d = %d", id, p, v->type, sons[p]);
	return CE_Success;
}
CorsairError CorsairFreeProperty(CorsairProperty *v) { if (v->type == CT_Int32_Array) delete[] v->value.int32_array.items; return CE_Success; }
CorsairError CorsairSubscribeForEvents(CorsairEventHandler h, void *) {
	surEvenement = h; noter("suivre les touches");
	// Avec FAUX_G=n, la touche Gn est tapée toutes les deux secondes.
	if (const char *g = getenv("FAUX_G")) std::thread([n = atoi(g)] { for (;;) { Sleep(2000); if (!surEvenement) return; touche(n, true); Sleep(50); if (surEvenement) touche(n, false); } }).detach();
	return CE_Success;
}
}
