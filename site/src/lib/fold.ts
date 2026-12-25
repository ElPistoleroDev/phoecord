// Text as the searches compare it. Lower case alone is not enough in Turkish: "İndir" becomes "i̇ndir"
// with a loose dot, and "I" becomes "i" where a Turkish keyboard types "ı". So i and ı count as one
// letter, and marks (ğ, ş, ü, й, ё) are left out on both sides.
export function fold(text: string): string {
  return text.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/ı/g, "i");
}
