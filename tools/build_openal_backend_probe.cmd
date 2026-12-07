@echo off
rem Builds the 32-bit OpenAL backend probe (tools/probe_openal_backend.cpp) into
rem local\audio\backend-probe-20261202\ (ignored); run the exe with that folder as its argument.
call "C:\BuildTools\GRID\VC\Auxiliary\Build\vcvarsamd64_x86.bat"
if errorlevel 1 exit /b 1
if not exist local\audio\backend-probe-20261202 mkdir local\audio\backend-probe-20261202
cl /nologo /W4 /WX /O2 /MT /std:c++20 /EHsc tools\probe_openal_backend.cpp /Fo:local\audio\backend-probe-20261202\probe-openal-backend.obj /Fe:local\audio\backend-probe-20261202\probe-openal-backend.exe /link /DYNAMICBASE /MANIFESTUAC:"level='asInvoker' uiAccess='false'" ole32.lib mmdevapi.lib winmm.lib
exit /b %errorlevel%
