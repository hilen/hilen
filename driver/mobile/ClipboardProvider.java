package org.hilen.mobile;

import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ContentProvider;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import android.webkit.MimeTypeMap;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.util.List;
import java.util.UUID;
import static java.nio.charset.StandardCharsets.UTF_8;

public final class ClipboardProvider extends ContentProvider {
    private static File directory(Context context, String group) {
        return new File(context.getCacheDir(), group);
    }

    private static boolean validName(String name) {
        return name != null && !name.isEmpty() && !name.equals(".") && !name.equals("..")
            && name.indexOf('/') < 0 && name.indexOf(0) < 0;
    }

    private static File snapshot(Context context, String group, String name) throws IOException {
        File folder = new File(directory(context, group), UUID.randomUUID().toString());
        if (!validName(name) || !folder.mkdirs()) throw new IOException("invalid clipboard file");
        return new File(folder, name);
    }

    private static Uri uri(Context context, File file) {
        return new Uri.Builder().scheme("content").authority(context.getPackageName() + ".clipboard")
            .appendPath(file.getParentFile().getName()).appendPath(file.getName()).build();
    }

    private File lookup(Uri uri) {
        List<String> path = uri.getPathSegments();
        if (path.size() != 2 || !path.get(0).matches("[a-f0-9-]{36}") || !validName(path.get(1))) return null;
        File root = directory(getContext(), "clipboard-out");
        File file = new File(new File(root, path.get(0)), path.get(1));
        return file.isFile() ? file : null;
    }

    @Override public boolean onCreate() { return true; }

    @Override public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        File file = lookup(uri);
        if (!"r".equals(mode) || file == null) throw new FileNotFoundException();
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override public String getType(Uri uri) {
        File file = lookup(uri);
        if (file == null) return null;
        String name = file.getName();
        int dot = name.lastIndexOf('.');
        String type = dot < 0 ? null : MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substring(dot + 1));
        return type == null ? "application/octet-stream" : type;
    }

    @Override public Cursor query(Uri uri, String[] columns, String where, String[] args, String order) {
        File file = lookup(uri);
        if (file == null) return null;
        if (columns == null) columns = new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
        MatrixCursor cursor = new MatrixCursor(columns);
        MatrixCursor.RowBuilder row = cursor.newRow();
        for (String column : columns) {
            if (OpenableColumns.DISPLAY_NAME.equals(column)) row.add(file.getName());
            else if (OpenableColumns.SIZE.equals(column)) row.add(file.length());
            else row.add(null);
        }
        return cursor;
    }

    @Override public Uri insert(Uri uri, ContentValues values) { throw new UnsupportedOperationException(); }
    @Override public int delete(Uri uri, String where, String[] args) { throw new UnsupportedOperationException(); }
    @Override public int update(Uri uri, ContentValues values, String where, String[] args) { throw new UnsupportedOperationException(); }

    private static ClipData prepare(Context context, int kind, byte[] input) throws IOException {
        if (kind == 0) return ClipData.newPlainText("", new String(input, UTF_8));
        ContentResolver resolver = context.getContentResolver();
        if (kind == 1) {
            File image = snapshot(context, "clipboard-out", "clipboard.png");
            Files.write(image.toPath(), input);
            return ClipData.newUri(resolver, "", uri(context, image));
        }
        ClipData data = null;
        for (String path : new String(input, UTF_8).split("\u0000")) {
            File source = new File(path);
            if (!source.isFile()) throw new IOException("expected a file");
            File copy = snapshot(context, "clipboard-out", source.getName());
            Files.copy(source.toPath(), copy.toPath());
            Uri item = uri(context, copy);
            if (data == null) data = ClipData.newUri(resolver, "", item);
            else data.addItem(resolver, new ClipData.Item(item));
        }
        return data;
    }

    private static String displayName(ContentResolver resolver, Uri item) {
        String[] columns = {OpenableColumns.DISPLAY_NAME};
        try (Cursor cursor = resolver.query(item, columns, null, null, null)) {
            if (cursor != null && cursor.moveToFirst() && validName(cursor.getString(0))) return cursor.getString(0);
        }
        return "clipboard";
    }

    static byte[] exchange(Context context, int kind, byte[] input) throws IOException {
        ClipboardManager manager = context.getSystemService(ClipboardManager.class);
        if (input != null) {
            manager.setPrimaryClip(prepare(context, kind, input));
            return input;
        }
        ClipData data = manager.getPrimaryClip();
        if (data == null || data.getItemCount() == 0) return null;
        if (kind == 0) {
            CharSequence text = data.getItemAt(0).getText();
            return text == null ? null : text.toString().getBytes(UTF_8);
        }
        ContentResolver resolver = context.getContentResolver();
        ByteArrayOutputStream output = new ByteArrayOutputStream();
        for (int i = 0; i < data.getItemCount(); i++) {
            Uri item = data.getItemAt(i).getUri();
            if (item == null || !"content".equals(item.getScheme())) return null;
            try (InputStream stream = resolver.openInputStream(item)) {
                if (stream == null) return null;
                if (kind == 1) {
                    if (!"image/png".equals(resolver.getType(item))) return null;
                    return stream.readAllBytes();
                }
                File copy = snapshot(context, "clipboard-in", displayName(resolver, item));
                Files.copy(stream, copy.toPath());
                output.write(copy.getAbsolutePath().getBytes(UTF_8));
                output.write(0);
            }
        }
        return output.toByteArray();
    }
}
