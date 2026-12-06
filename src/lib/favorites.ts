// Per-ECU "Personal" parameter favorites, persisted in localStorage.
//
// opensdx's bundled `opensdx.sqlite` is intentionally read-only, so there's
// nowhere in the DB to store user-specific customizations. Real SDX has an
// analogous always-present "PERSONALI"/"PERSONAL" group (ID_GROUP=0) that is
// edited by writing into the shared database. Since our DB can't be written
// to, we use localStorage as a functional substitute for the same UX concept, scoped per ECU.

const key = (ecuId: number) => `opensdx.favorites.${ecuId}`;

export function getFavorites(ecuId: number): number[] {
  try {
    const raw = localStorage.getItem(key(ecuId));
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter((v): v is number => typeof v === "number");
  } catch {
    return [];
  }
}

export function toggleFavorite(ecuId: number, parameterId: number): number[] {
  const current = getFavorites(ecuId);
  const next = current.includes(parameterId)
    ? current.filter((id) => id !== parameterId)
    : [...current, parameterId];
  try {
    localStorage.setItem(key(ecuId), JSON.stringify(next));
  } catch {
    // ignore (private browsing / storage disabled) — in-memory state still updates
  }
  return next;
}
