# Compile le faux iCUE dans le dossier donné. Demande iCUESDK.h dans D:\work\thirdparty\icuesdk.
param([Parameter(Mandatory)][string]$Dossier)
$vs = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
$inc = 'D:\work\thirdparty\icuesdk\x\iCUESDK\include'
New-Item -ItemType Directory -Force $Dossier | Out-Null
cmd /c "`"$vs`" >nul && cl /nologo /LD /EHsc /MT /std:c++17 /utf-8 /D_CRT_SECURE_NO_WARNINGS /DCORSAIR_ICUE_SDK_DLL /I`"$inc`" /Fo`"$Dossier\\`" /Fe`"$Dossier\iCUESDK.x64_2019.dll`" `"$PSScriptRoot\faux.cpp`""
if ($LASTEXITCODE) { throw 'Le faux iCUE ne compile pas.' }
