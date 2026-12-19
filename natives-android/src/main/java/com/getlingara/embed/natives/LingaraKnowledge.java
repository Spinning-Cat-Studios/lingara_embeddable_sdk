package com.getlingara.embed.natives;

import android.content.Context;
import android.content.pm.PackageManager;
import android.content.res.AssetManager;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * Puts a game's dialogue {@code knowledge} files where the core can read them (ADR 18.12.26h §8).
 *
 * <p>An Android game's assets live inside its APK, and SQLite cannot open a file there, so the
 * files are copied to app storage once and the directory is passed as the config's {@code
 * knowledge_dir}:
 *
 * <pre>{@code
 * String dir = LingaraKnowledge.install(context, "lingara/knowledge");
 * LingaraEmbedJava.builder().knowledgeDir(Path.of(dir)) // or EmbedConfig(knowledgeDir = dir)
 * }</pre>
 *
 * <p>Plain Java: this module has no Kotlin plugin.
 */
public final class LingaraKnowledge {
  /** The folder under {@code noBackupFilesDir}: a copy of the APK's assets is never backed up. */
  private static final String FOLDER = "lingara-knowledge";

  private static final String SUFFIX = ".sqlite";

  private LingaraKnowledge() {}

  /**
   * Copies each {@code *.sqlite} directly under {@code assetFolder} to {@code
   * noBackupFilesDir/lingara-knowledge/}, when its copy is absent or older than the package's
   * {@code lastUpdateTime}, so an app update brings new files and an ordinary start copies nothing.
   * Each file is written beside its target and renamed over it, so a copy cut short never stands as
   * the file. Call it before the handle starts, off the main thread for large files.
   *
   * @param context any context of the game's package
   * @param assetFolder the folder in {@code assets/}, e.g. {@code lingara/knowledge}
   * @return the directory's absolute path, for {@code knowledge_dir}
   * @throws IOException when an asset cannot be read or the copy cannot be written
   */
  public static String install(Context context, String assetFolder) throws IOException {
    File dir = new File(context.getNoBackupFilesDir(), FOLDER);
    if (!dir.isDirectory() && !dir.mkdirs()) {
      throw new IOException("cannot create " + dir);
    }
    String folder = trimSlashes(assetFolder);
    AssetManager assets = context.getAssets();
    String[] names = assets.list(folder);
    if (names != null) {
      long updated = lastUpdateTime(context);
      for (String name : names) {
        if (!name.endsWith(SUFFIX)) {
          continue;
        }
        File target = new File(dir, name);
        if (!target.isFile() || target.lastModified() < updated) {
          copy(assets, folder.isEmpty() ? name : folder + "/" + name, target);
        }
      }
    }
    return dir.getAbsolutePath();
  }

  private static String trimSlashes(String folder) {
    int start = 0;
    int end = folder.length();
    while (start < end && folder.charAt(start) == '/') {
      start++;
    }
    while (end > start && folder.charAt(end - 1) == '/') {
      end--;
    }
    return folder.substring(start, end);
  }

  @SuppressWarnings("deprecation") // the PackageInfoFlags overload is API 33; minSdk is 23
  private static long lastUpdateTime(Context context) throws IOException {
    try {
      return context.getPackageManager().getPackageInfo(context.getPackageName(), 0).lastUpdateTime;
    } catch (PackageManager.NameNotFoundException e) {
      throw new IOException("the game's own package is not installed", e);
    }
  }

  private static void copy(AssetManager assets, String path, File target) throws IOException {
    File partial = new File(target.getParentFile(), target.getName() + ".part");
    try (InputStream in = assets.open(path);
        OutputStream out = new FileOutputStream(partial)) {
      byte[] buffer = new byte[64 * 1024];
      int read;
      while ((read = in.read(buffer)) != -1) {
        out.write(buffer, 0, read);
      }
    }
    if (!partial.renameTo(target)) {
      partial.delete();
      throw new IOException("cannot move " + partial + " to " + target);
    }
  }
}
