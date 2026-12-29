# Prints what BosBooks 0.8.25's backup prints. A file named "fail" makes it miss a file.
[ "$1" = --url ] && [ "$3" = --dest ] || { echo "wrong arguments: $*" >&2; exit 64; }
[ -z "${BOSBOOKS_BUSINESS-$FRESHBOS_BUSINESS}" ] || { echo "backup targets a different business" >&2; exit 1; }
grep -q "$BACKUP_TOKEN" secret.json || { echo "Backup failed: GET /api/admin/export failed (404)" >&2; exit 1; }
mkdir -p "$4/freshbos-stand-in"
echo "$BACKUP_TOKEN" > "$4/freshbos-stand-in/code-used.txt"
echo "Backup written to $4/freshbos-stand-in (12 rows in 3 tables, 2 of 2 files in files/)"
[ ! -e fail ] || { echo "Backup failed: 1 of 2 files couldn't be downloaded (listed in missing-files.txt). The database part of the backup is complete." >&2; exit 1; }
