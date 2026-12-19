# lingara-embed-natives-android

The native library behind [`lingara-embed-kotlin`](../kotlin/README.md) and
[`lingara-embed-java`](../java/README.md) on Android: an AAR carrying
`arm64-v8a` (API 23+, 16 KB pages, as Google Play requires from Android 15),
JNA's own AAR, the `INTERNET` permission, and the consumer R8 rules JNA needs.

Add it beside the kit, at the same version: in a libGDX project, in the
`android` module. A minified build needs no rules of its own. The kit ships
arm64 only, so test on an arm64 device or emulator image.

## Knowledge

The library carries the SQLite reader for a dialogue's `knowledge` file
(ADR 18.12.26h), but SQLite cannot open a file inside the APK. Ship the files
under an asset folder and copy them out with
**`com.getlingara.embed.natives.LingaraKnowledge`** before the handle starts:

```java
String dir = LingaraKnowledge.install(context, "lingara/knowledge");
```

`install(Context, String assetFolder)` copies each `*.sqlite` directly under
that folder to `noBackupFilesDir/lingara-knowledge/`, when the copy is absent
or older than the package's `lastUpdateTime` (so an app update brings new files
and an ordinary start copies nothing), and returns the directory's absolute
path: pass it as `EmbedConfig(knowledgeDir = dir)` in Kotlin or
`builder().knowledgeDir(Path.of(dir))` in Java. Each file is written beside its
target and renamed over it, so an interrupted copy never stands as the file. It
throws `IOException` when an asset cannot be read or the copy cannot be
written; call it off the main thread for large files.

### What knowledge adds

Not measured yet. `tools/knowledge-size/measure.sh jvm android-arm64` builds
this library with and without the reader and prints what it adds, raw and
deflated into the AAR (ADR 18.12.26h §9). The figure, with its version and
date, lands here and in the ADR's As built once it has run.
