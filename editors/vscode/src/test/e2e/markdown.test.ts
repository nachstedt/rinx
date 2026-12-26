import * as assert from 'assert';
import * as path from 'path';
import * as vscode from 'vscode';
import type { RinxApi } from '../../extension';
import { waitFor } from './wait';

/** The file `name` of the fixture workspace, whose Sphinx project `sphinx/` reads Markdown. */
function workspaceFile(name: string): vscode.Uri {
    const root = vscode.workspace.workspaceFolders?.[0].uri.fsPath ?? '';
    return vscode.Uri.file(path.join(root, name));
}

/** The extension's API, once it is active and the workspace is indexed. */
async function rinx(): Promise<RinxApi> {
    const extension = vscode.extensions.getExtension<RinxApi>('nachstedt.rinx');
    assert.ok(extension, 'the extension is installed');
    const api = extension.isActive ? extension.exports : await extension.activate();
    await waitFor('the index to be ready', () => api.indexStatus()?.state === 'ready');
    return api;
}

/** The codes of the diagnostics rinx shows on `uri`. */
function codesFor(uri: vscode.Uri): string[] {
    return vscode.languages
        .getDiagnostics(uri)
        .filter((diagnostic) => diagnostic.source === 'rinx')
        .map(({ code }) => (typeof code === 'object' ? String(code.value) : String(code)));
}

suite('Markdown (e2e)', () => {
    teardown(async () => {
        await vscode.commands.executeCommand('workbench.action.closeAllEditors');
    });

    test('a page of a project is diagnosed as Markdown', async () => {
        // Given
        await rinx();
        const guide = workspaceFile('sphinx/guide.md');

        // When
        const document = await vscode.workspace.openTextDocument(guide);
        await vscode.window.showTextDocument(document);

        // Then
        assert.strictEqual(document.languageId, 'markdown');
        await waitFor('the unknown directive', () => codesFor(guide).includes('directive.unknown'));
    });

    test('a role completes the labels of the project', async () => {
        // Given — the cursor stands after "See {ref}`".
        await rinx();
        const guide = workspaceFile('sphinx/guide.md');
        await vscode.window.showTextDocument(guide);

        // When
        const list = await vscode.commands.executeCommand<vscode.CompletionList>(
            'vscode.executeCompletionItemProvider',
            guide,
            new vscode.Position(8, 10),
        );

        // Then
        const labels = list.items.map(({ label }) => (typeof label === 'string' ? label : label.label));
        assert.ok(labels.includes('guide-label'), JSON.stringify(labels));
    });

    test('the preview shows a page of a project, and its diagram', async () => {
        // Given
        const api = await rinx();
        const guide = workspaceFile('sphinx/guide.md');
        await vscode.window.showTextDocument(guide);
        await waitFor('the icon of the preview', () => api.projectMarkdown().includes(guide.toString()));

        // When
        await vscode.commands.executeCommand('rinx.showPreview');

        // Then
        await waitFor('the page of guide.md', () => api.previewHtml()?.includes('Guide in Markdown'));
        const drawn = await waitFor('the diagram drawn', () => api.previewDiagrams());
        assert.deepStrictEqual(drawn, { type: 'diagrams', drawn: 1, failed: [] });
    });

    test('the preview follows the editor to Markdown, and scrolls it', async () => {
        // Given — the preview of another page
        const api = await rinx();
        await vscode.window.showTextDocument(workspaceFile('sphinx/index.rst'));
        await vscode.commands.executeCommand('rinx.showPreview');
        await waitFor('the page of index.rst', () => api.previewHtml()?.includes('Only an excluded draft'));

        // When
        const editor = await vscode.window.showTextDocument(workspaceFile('sphinx/scrolled.md'), {
            viewColumn: vscode.ViewColumn.One,
        });

        // Then — paragraph 25 names its line, 54 counted from 0
        await waitFor('the page of scrolled.md', () =>
            api.previewHtml()?.includes('<p data-source-line="54">Paragraph 25 '),
        );
        // — and the reader scrolling the page to paragraph 40 scrolls the
        // editor, which shows a few lines of context above it
        api.scrollPreviewTo(84);
        await waitFor(
            () => `the editor scrolled, now at ${editor.visibleRanges[0]?.start.line}`,
            () => {
                const top = editor.visibleRanges[0]?.start.line ?? -1;
                return top <= 84 && top >= 74;
            },
        );
    });

    test('nothing is shown for a README outside every project', async () => {
        // Given — the preview of a page
        const api = await rinx();
        const readme = workspaceFile('README.md');
        const guide = workspaceFile('sphinx/guide.md');
        await vscode.window.showTextDocument(guide);
        await waitFor('the icon of the preview', () => api.projectMarkdown().includes(guide.toString()));
        await vscode.commands.executeCommand('rinx.showPreview');
        await waitFor('the page of guide.md', () => api.previewHtml()?.includes('Guide in Markdown'));

        // When
        await vscode.window.showTextDocument(readme, { viewColumn: vscode.ViewColumn.One });

        // Then — no icon, and the preview stays with the page
        await waitFor('no icon of the preview', () => api.projectMarkdown().length === 0);
        assert.deepStrictEqual(codesFor(readme), []);
        assert.ok(api.previewHtml()?.includes('Guide in Markdown'));
    });
});
