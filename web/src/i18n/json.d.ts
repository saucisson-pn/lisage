// JSON locale dictionaries import as flat string maps without touching
// tsconfig (type-checker configuration is protected): resolveJsonModule stays
// off, this declaration types the "*.json" imports instead.
declare module "*.json" {
  const content: Record<string, string>;
  export default content;
}
