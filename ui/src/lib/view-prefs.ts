/**
 * Sort order for project grids.
 * The URL wins (bookmarkable views); otherwise the user's last choice, kept in their account.
 */
import { usePreferences } from "@/lib/preferences";

export type SortOption = { id: string; label: string; sort: string; order: "asc" | "desc" };

const PROJECT_SORTS: SortOption[] = [
  { id: "updated-desc", label: "Recently updated", sort: "updated", order: "desc" },
  { id: "updated-asc", label: "Oldest updated", sort: "updated", order: "asc" },
  { id: "created-desc", label: "Newest added", sort: "created", order: "desc" },
  { id: "created-asc", label: "Oldest added", sort: "created", order: "asc" },
  { id: "modified-desc", label: "Newest files", sort: "modified", order: "desc" },
  { id: "modified-asc", label: "Oldest files", sort: "modified", order: "asc" },
  { id: "name-asc", label: "Name A–Z", sort: "name", order: "asc" },
  { id: "name-desc", label: "Name Z–A", sort: "name", order: "desc" },
  { id: "size-desc", label: "Largest", sort: "size", order: "desc" },
  { id: "size-asc", label: "Smallest", sort: "size", order: "asc" },
  { id: "files-desc", label: "Most files", sort: "files", order: "desc" },
  { id: "files-asc", label: "Fewest files", sort: "files", order: "asc" },
];

/** Library sorts; the first is the default. */
export const LIBRARY_SORTS = PROJECT_SORTS;

/** Collection page sorts: when it was added to the collection, then the library sorts. */
export const COLLECTION_SORTS: SortOption[] = [
  { id: "added-desc", label: "Recently added here", sort: "added", order: "desc" },
  { id: "added-asc", label: "First added here", sort: "added", order: "asc" },
  ...PROJECT_SORTS,
];

/** Projects loaded per infinite-scroll batch. */
export const PAGE_SIZE = 48;

/**
 * The current sort for one kind of page: from the URL params `sort` and `order`, else the
 * user's last choice (`preference`), else the default. `chooseSort` returns the URL changes to
 * apply and remembers the choice.
 */
export function useViewPrefs(preference: "library_sort" | "collection_sort", options: SortOption[], params: URLSearchParams) {
  const [preferences, savePreferences] = usePreferences();
  const fallbackSort = options.find((o) => o.id === preferences[preference]) ?? options[0];
  const sortParam = params.get("sort");
  const orderParam = params.get("order");
  const sort =
    options.find((o) => o.sort === sortParam && o.order === orderParam) ?? (sortParam ? options[0] : fallbackSort);

  return {
    sort,
    /** URL changes for picking a sort. */
    chooseSort(id: string): Record<string, string> {
      const o = options.find((x) => x.id === id) ?? options[0];
      savePreferences({ [preference]: o.id });
      return { sort: o.sort, order: o.order };
    },
  };
}
