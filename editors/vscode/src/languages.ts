// The languages rinx reads, by their VS Code ids: the one list of them.
//
// package.json cannot read it, so it names them again: in `activationEvents`,
// in the `when` of the preview's title-bar icon, in `semanticTokenScopes` and in
// `configurationDefaults`. A unit test compares the two.

/** The language ids of the documents that the server and the preview are for. */
export const DOCUMENT_LANGUAGES: readonly string[] = ['restructuredtext', 'markdown'];

/** Whether a document in the language `languageId` is one rinx reads. */
export function isDocumentLanguage(languageId: string): boolean {
    return DOCUMENT_LANGUAGES.includes(languageId);
}
