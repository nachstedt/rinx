import * as assert from 'assert';
import * as vscode from 'vscode';
import { quickFixEdit } from './quickFixes';
import { waitFor } from './wait';

const SUPPRESS = 'Suppress directive.unknown with .. noqa:';

/** An untitled document showing `content`, once the server has reported a problem in it. */
async function openWithProblem(content: string): Promise<vscode.TextDocument> {
    const document = await vscode.workspace.openTextDocument({ language: 'restructuredtext', content });
    await vscode.window.showTextDocument(document);
    await waitFor('the unknown directive', () => vscode.languages.getDiagnostics(document.uri).length > 0);
    return document;
}

suite('Language server quick fixes (e2e)', () => {
    teardown(async () => {
        await vscode.commands.executeCommand('workbench.action.closeAllEditors');
    });

    test('a noqa quick fix silences the diagnostic it is offered for', async () => {
        // Given — an unknown directive inside a note's body
        const document = await openWithProblem('.. note::\n\n   First.\n\n   .. foo::\n');

        // When
        await vscode.workspace.applyEdit(await quickFixEdit(document.uri, new vscode.Range(4, 0, 4, 0), SUPPRESS));

        // Then — written at the body's indentation, and the squiggle gone
        assert.strictEqual(
            document.getText(),
            '.. note::\n\n   First.\n\n   .. noqa: directive.unknown\n\n   .. foo::\n',
        );
        await waitFor('no diagnostics', () => vscode.languages.getDiagnostics(document.uri).length === 0);
        await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');
    });

    test('a quick fix is offered though a provider registered meanwhile cancels the request', async () => {
        // Given
        const document = await openWithProblem('.. foo::\n');

        // When — a provider for another language is registered while VS Code asks for the fixes
        const asked = quickFixEdit(document.uri, new vscode.Range(0, 0, 0, 0), SUPPRESS);
        const registered = vscode.languages.registerCodeActionsProvider('plaintext', { provideCodeActions: () => [] });
        try {
            const edit = await asked;

            // Then
            assert.ok(edit.has(document.uri));
        } finally {
            registered.dispose();
            await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');
        }
    });
});
