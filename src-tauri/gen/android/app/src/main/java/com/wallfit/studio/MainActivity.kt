package com.wallfit.studio

import android.content.ClipData
import android.content.ContentValues
import android.content.Intent
import android.os.Bundle
import android.os.Environment
import android.provider.MediaStore
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.content.FileProvider
import org.json.JSONObject
import java.io.File

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }

  // Runs before the first page load, so the bridge is visible to the app's JavaScript.
  override fun onWebViewCreate(webView: WebView) {
    webView.addJavascriptInterface(GalleryBridge(), "WallFitAndroid")
  }

  /** Each method returns JSON: {"ok":true,"location":...} or {"ok":false,"error":...}. */
  inner class GalleryBridge {
    @JavascriptInterface
    fun saveToGallery(cacheFilePath: String, displayName: String, mimeType: String): String =
      reply {
        val source = cachedExport(cacheFilePath)
        val values = ContentValues().apply {
          put(MediaStore.Images.Media.DISPLAY_NAME, displayName)
          put(MediaStore.Images.Media.MIME_TYPE, mimeType)
          put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/WallFit")
          put(MediaStore.Images.Media.IS_PENDING, 1)
        }
        val collection = MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        val uri = contentResolver.insert(collection, values)
          ?: error("Could not create a gallery entry")
        try {
          val output = contentResolver.openOutputStream(uri) ?: error("Could not open the gallery entry")
          output.use { out -> source.inputStream().use { it.copyTo(out) } }
          values.clear()
          values.put(MediaStore.Images.Media.IS_PENDING, 0)
          contentResolver.update(uri, values, null, null)
        } catch (e: Exception) {
          contentResolver.delete(uri, null, null)
          throw e
        }
        uri.toString()
      }

    @JavascriptInterface
    fun shareFile(cacheFilePath: String, mimeType: String): String =
      reply {
        val source = cachedExport(cacheFilePath)
        val uri = FileProvider.getUriForFile(this@MainActivity, "$packageName.fileprovider", source)
        val send = Intent(Intent.ACTION_SEND).apply {
          type = mimeType
          putExtra(Intent.EXTRA_STREAM, uri)
          clipData = ClipData.newRawUri(source.name, uri)
          addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        runOnUiThread { startActivity(Intent.createChooser(send, "Share wallpaper")) }
        uri.toString()
      }

    // Only files the app exported into its own cache may leave through the bridge.
    private fun cachedExport(path: String): File {
      val file = File(path).canonicalFile
      require(file.path.startsWith(cacheDir.canonicalPath + File.separator) && file.isFile) {
        "Not an exported wallpaper"
      }
      return file
    }

    private fun reply(action: () -> String): String =
      try {
        JSONObject().put("ok", true).put("location", action()).toString()
      } catch (e: Exception) {
        JSONObject().put("ok", false).put("error", e.message ?: e.toString()).toString()
      }
  }
}
