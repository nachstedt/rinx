// Asking VS Code for a quick fix the way its editor does.
//
// VS Code cancels a running request for quick fixes when an extension, or VS
// Code itself, registers a code action provider for any language: the providers
// that have answered are kept, the others' answers dropped, or the request
// fails as `Canceled`. The editor then asks again, but
// `vscode.executeCodeActionProvider` does not, and no API says when a provider
// is registered, so the tests ask again themselves.

import * as vscode from 'vscode';
import { waitFor } from './wait';

/** Whether `error` says VS Code cancelled a request; it crosses processes, so only its name is kept. */
function isCancellation(error: unknown): boolean {
    return error instanceof Error && error.name === 'Canceled';
}

/** The quick fixes VS Code collects for `range` of `uri`, or `undefined` when it cancels the request. */
async function quickFixesAt(uri: vscode.Uri, range: vscode.Range): Promise<vscode.CodeAction[] | undefined> {
    try {
        const found = await vscode.commands.executeCommand<(vscode.CodeAction | vscode.Command)[]>(
            'vscode.executeCodeActionProvider',
            uri,
            range,
            vscode.CodeActionKind.QuickFix.value,
        );
        // A `Command` names its command by a string, an action by an object.
        return (found ?? []).filter((action): action is vscode.CodeAction => typeof action.command !== 'string');
    } catch (error) {
        if (isCancellation(error)) {
            return undefined;
        }
        throw error;
    }
}

/**
 * The edit of the quick fix `title` for `range` of `uri`, once VS Code offers
 * it — found by title, since VS Code adds fixes of its own (its chat's "Fix").
 */
export async function quickFixEdit(uri: vscode.Uri, range: vscode.Range, title: string): Promise<vscode.WorkspaceEdit> {
    let offered: string[] | undefined;
    return waitFor(
        () => `the quick fix '${title}' with its edit, last among ${JSON.stringify(offered ?? 'a cancelled request')}`,
        async () => {
            const fixes = await quickFixesAt(uri, range);
            offered = fixes?.map((fix) => fix.title);
            return fixes?.find((fix) => fix.title === title)?.edit;
        },
    );
}
