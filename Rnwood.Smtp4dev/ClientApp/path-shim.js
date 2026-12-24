export const sep = "/";
export const delimiter = ":";
export function join(...parts) {
  return parts.filter(Boolean).join("/").replace(/\/+/g, "/");
}
export function basename(p) {
  return String(p).split("/").pop();
}
export function dirname(p) {
  const parts = String(p).split("/");
  parts.pop();
  return parts.join("/") || ".";
}
export function extname(p) {
  const base = basename(p);
  const index = base.lastIndexOf(".");
  return index > 0 ? base.slice(index) : "";
}
export function resolve(...parts) {
  return join(...parts);
}
export default { sep, delimiter, join, basename, dirname, extname, resolve };
