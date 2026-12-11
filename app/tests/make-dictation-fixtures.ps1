$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Speech
$directory = Join-Path $PSScriptRoot '../../analysis/test-fixtures/buffered'
[void](New-Item -ItemType Directory -Force -Path $directory)
$paragraph = 'Hoy revisamos el funcionamiento de la aplicación de dictado. Quiero escribir un mensaje completo y conservar todas las palabras, sin repeticiones ni frases cortadas. Mientras hablo, puedo explicar una idea con tranquilidad y continuar con otra oración. Al terminar, el texto debe aparecer completo en el documento. Los girasoles necesitan luz y agua para crecer. Mi compañera prepara una lista de materiales para el proyecto. Mañana revisaremos los resultados y guardaremos las correcciones que sean necesarias.'
$continuous = 'Vamos a comprobar una explicación larga sobre el trabajo que estamos realizando porque necesitamos que el reconocimiento mantenga el contexto y conserve las palabras incluso cuando una persona habla de manera continua sin detenerse demasiado para que al terminar podamos leer la explicación completa y encontrar cada una de las ideas en el mismo orden y también necesitamos escribir nombres como Microsoft y Windows además de números como trescientos veinticinco y cuarenta y dos y después continuar con el resto de la explicación sin repetir el principio ni perder lo que hemos dicho al final de cada fragmento'
$long = $paragraph + ' Ahora revisaremos otra situación. En una clase explico que tres equis más cuatro es igual a cero. Después dicto una dirección, escribo una pregunta y continúo explicando un procedimiento con varios pasos. Primero debemos abrir el documento. Luego tenemos que revisar la información y corregir los nombres que estén mal escritos. Finalmente, necesitamos guardar el archivo y comprobar que el contenido esté completo. ' + $continuous + ' Esta es la última parte del mensaje. Al llegar aquí, ninguna oración anterior debe desaparecer. La aplicación conserva el sentido de lo que digo y termina el párrafo con estas palabras: gracias por escuchar.'
$cases = @{ parrafo = $paragraph; continuo = $continuous; largo = $long }
$synth = New-Object System.Speech.Synthesis.SpeechSynthesizer
try {
    $synth.SelectVoice('Microsoft Sabina Desktop')
    $synth.Rate = 0
    $format = [System.Speech.AudioFormat.SpeechAudioFormatInfo]::new(16000,
        [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen, [System.Speech.AudioFormat.AudioChannel]::Mono)
    foreach ($name in @('parrafo', 'continuo', 'largo')) {
        $synth.SetOutputToWaveFile((Join-Path $directory "$name.wav"), $format)
        $synth.Speak($cases[$name])
        $synth.SetOutputToNull()
        [IO.File]::WriteAllText((Join-Path $directory "$name.txt"), $cases[$name], [Text.UTF8Encoding]::new($false))
    }
} finally { $synth.Dispose() }
Get-ChildItem -LiteralPath $directory -Filter '*.wav' | Select-Object Name,Length
