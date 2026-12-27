# Vozbit 0.6.8

## Cambios

- **Dictado.** Se redujo el trabajo previo a la transcripción y se ajustó el procesamiento de audio y Parakeet para mejorar la espera tras hablar. El atajo de dictado literal entrega la salida del motor sin reglas adicionales de formato ni diccionario.
- **Texto.** Se revisó el tratamiento local de puntuación, mayúsculas, números y expresiones matemáticas. La conversión sigue siendo conservadora para no cambiar comparaciones o palabras corrientes por símbolos.
- **Diccionario.** Las correcciones recientes aparecen en una lista y se pueden deshacer. Las variantes que dependen de una frase se conservan como reglas de contexto.
- **Ajustes y avisos.** Se añadió un aviso opcional antes del límite de dos minutos de grabación y se pulieron los selectores y mensajes de la interfaz.

## Alcance

El aprendizaje automático requiere que el editor permita observar la corrección en el campo donde se insertó el dictado. No todos los chats y editores exponen esos cambios a Windows. El dictado literal no modifica el motor de reconocimiento.

El instalador para Windows x64 incluye los motores y modelos locales. Las sumas SHA-256 de esta versión se adjuntan al lanzamiento en GitHub.
