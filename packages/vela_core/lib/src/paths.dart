/// A szám címe: a címkéből, vagy ha nincs, a fájlnévből (kiterjesztés nélkül).
String trackTitle(String path, String? tagTitle) {
  if (tagTitle != null && tagTitle.isNotEmpty) return tagTitle;
  final name = path.split(RegExp(r'[\\/]')).last;
  final dot = name.lastIndexOf('.');
  return dot > 0 ? name.substring(0, dot) : name;
}

/// A szám mappájának neve.
String folderName(String path) {
  final parts = path.split(RegExp(r'[\\/]'));
  return parts.length >= 2 ? parts[parts.length - 2] : '';
}
