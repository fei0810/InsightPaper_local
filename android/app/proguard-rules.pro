# The answer's page calls these through addJavascriptInterface.
-keepclassmembers class com.wisp.study.android.ui.AnswerBridge {
    @android.webkit.JavascriptInterface <methods>;
}

# PDFBox can optionally transcode JPEG 2000. Signing appends a lossless ink image without
# decoding the existing images. Viewing, including any JPX content, uses Android's PdfRenderer.
-dontwarn com.gemalto.jp2.JP2Decoder
-dontwarn com.gemalto.jp2.JP2Encoder
