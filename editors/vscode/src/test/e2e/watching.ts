// VS Code reporting the workspace's file changes.
//
// Its watcher starts in the background once the window is restored, and a
// change made before is never reported. No API says when it runs, so the tests
// change a file no feature reads until one of its changes is.

import * as path from 'path';
import * as vscode from 'vscode';
import { waitFor } from './wait';

/** The file written, at the root of the workspace. */
const PROBE = 'watching.probe';

function probe(): vscode.Uri {
    const root = vscode.workspace.workspaceFolders?.[0].uri.fsPath ?? '';
    return vscode.Uri.file(path.join(root, PROBE));
}

/** Runs `wait` while a file no feature reads changes again and again. */
export async function whileFilesChange<T>(wait: () => Promise<T>): Promise<T> {
    const write = () => void vscode.workspace.fs.writeFile(probe(), Buffer.from(String(Date.now())));
    write();
    const writing = setInterval(write, 500);
    try {
        return await wait();
    } finally {
        clearInterval(writing);
    }
}

/** Waits until VS Code reports the workspace's file changes. */
export async function watching(): Promise<void> {
    const watcher = vscode.workspace.createFileSystemWatcher(`**/${PROBE}`);
    let seen = false;
    watcher.onDidCreate(() => (seen = true));
    watcher.onDidChange(() => (seen = true));
    try {
        await whileFilesChange(() => waitFor('a file change to be reported', () => seen));
    } finally {
        watcher.dispose();
    }
}

/** Deletes the file written, for a suite's teardown. */
export async function removeProbe(): Promise<void> {
    try {
        await vscode.workspace.fs.delete(probe(), { useTrash: false });
    } catch {
        // Never written: the test failed before.
    }
}
