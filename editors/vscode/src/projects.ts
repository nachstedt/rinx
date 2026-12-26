// Which Markdown is rinx's: VS Code opens every README as Markdown, so the
// language server starts for one only in a workspace holding a project
// (`holdsProject`), and the preview's icon and the panel take only the
// Markdown files that the server says a project holds. reStructuredText is
// always rinx's: next to nobody writes that for another tool.

import * as vscode from 'vscode';
import { isDocumentLanguage } from './languages';
import type { ProjectStatus } from './status';

/** The request the server answers with the project holding a document. */
export const DOCUMENT_PROJECT_METHOD = 'rinx/documentProject';

/** What the `when` clause of the preview's icon looks a Markdown file up in. */
export const PROJECT_MARKDOWN_KEY = 'rinx.projectMarkdown';

/** The folders holding other projects' files, which no search for a project enters. */
export const FOREIGN_FOLDERS = '**/{node_modules,.*,bazel-*}/**';

/** The files saying which modules a Bazel workspace depends on, within its folder. */
export const BAZEL_MODULE_FILES = '{MODULE.bazel,**/*.MODULE.bazel,WORKSPACE,WORKSPACE.bazel}';

/** What is asked of the language client about a document's project. */
export interface ProjectClient {
    sendRequest(method: string, params: { textDocument: { uri: string } }): Promise<ProjectStatus | null>;
}

/** The part of a document that says whether it is rinx's. */
export type DocumentLike = Pick<vscode.TextDocument, 'uri' | 'languageId'>;

/** Whether rinx reads `document` whatever project it is in: reStructuredText. */
export function isAlwaysRead(document: DocumentLike): boolean {
    return document.languageId === 'restructuredtext';
}

/**
 * Whether `document` is one the preview shows: reStructuredText, or Markdown
 * that `client` says a project holds — none while no server runs.
 */
export async function isProjectDocument(client: ProjectClient | undefined, document: DocumentLike): Promise<boolean> {
    if (isAlwaysRead(document)) return true;
    if (!client || !isDocumentLanguage(document.languageId)) return false;
    try {
        const params = { textDocument: { uri: document.uri.toString() } };
        return (await client.sendRequest(DOCUMENT_PROJECT_METHOD, params)) !== null;
    } catch {
        // A server stopping, or an older one, which knows no such request.
        return false;
    }
}

/** The addresses of the Markdown files among `documents` that a project holds, each once. */
export async function projectMarkdown(
    client: ProjectClient | undefined,
    documents: readonly DocumentLike[],
): Promise<string[]> {
    const candidates = documents.filter((document) => !isAlwaysRead(document));
    const held = await Promise.all(candidates.map((document) => isProjectDocument(client, document)));
    return [...new Set(candidates.filter((_, index) => held[index]).map((document) => document.uri.toString()))];
}

/** Whether `text`, a file declaring a Bazel workspace's modules, names rinx outside a comment. */
export function namesRinx(text: string): boolean {
    return text.split('\n').some((line) => /\brinx\b/.test(line.replace(/#.*/, '')));
}

/** What the search for a project needs of the workspace, so a test can stand in for it. */
export interface WorkspaceFiles {
    /** Whether a `conf.py` is in the workspace. */
    hasConf(): Promise<boolean>;
    /** The texts of the files declaring the workspace's Bazel modules. */
    moduleFiles(): Promise<string[]>;
}

/** Whether the workspace holds a project: a Sphinx one, or a Bazel workspace depending on rinx. */
export async function holdsProject(files: WorkspaceFiles): Promise<boolean> {
    return (await files.hasConf()) || (await files.moduleFiles()).some(namesRinx);
}

/** The open workspace's files. */
export const WORKSPACE_FILES: WorkspaceFiles = {
    hasConf: async () => (await vscode.workspace.findFiles('**/conf.py', FOREIGN_FOLDERS, 1)).length > 0,
    moduleFiles: async () => {
        const folders = vscode.workspace.workspaceFolders ?? [];
        const found = await Promise.all(
            folders.map((folder) =>
                vscode.workspace.findFiles(new vscode.RelativePattern(folder, BAZEL_MODULE_FILES), FOREIGN_FOLDERS),
            ),
        );
        return Promise.all(
            found.flat().map(async (uri) => {
                try {
                    return new TextDecoder().decode(await vscode.workspace.fs.readFile(uri));
                } catch {
                    // Deleted since it was found.
                    return '';
                }
            }),
        );
    },
};

/** Starts something once: when told to, or when a check finds that it is needed. */
export class StartWhenNeeded {
    private started = false;

    constructor(
        private readonly run: () => void,
        private readonly isNeeded: () => Promise<boolean>,
    ) {}

    /** Starts it, unless it was started before. */
    start(): void {
        if (this.started) return;
        this.started = true;
        this.run();
    }

    /** Starts it if it is needed now. */
    async check(): Promise<void> {
        if (!this.started && (await this.isNeeded())) this.start();
    }
}

/**
 * Calls `starter` when the language server may be needed: at once for an open
 * reStructuredText document and when one is opened, and otherwise once the
 * workspace holds a project.
 */
export function watchForProjects(starter: StartWhenNeeded): vscode.Disposable {
    const check = () => void starter.check();
    const startFor = (document: vscode.TextDocument) => {
        if (isAlwaysRead(document)) starter.start();
    };
    const watcher = vscode.workspace.createFileSystemWatcher(
        '**/{conf.py,MODULE.bazel,*.MODULE.bazel,WORKSPACE,WORKSPACE.bazel}',
    );
    watcher.onDidCreate(check);
    watcher.onDidChange(check);
    vscode.workspace.textDocuments.forEach(startFor);
    check();
    return vscode.Disposable.from(
        watcher,
        vscode.workspace.onDidOpenTextDocument(startFor),
        vscode.workspace.onDidChangeWorkspaceFolders(check),
    );
}

/**
 * Keeps the visible Markdown files that a project holds in the context key
 * {@link PROJECT_MARKDOWN_KEY}, for the preview's icon to show on those alone.
 */
export class ProjectMarkdownContext implements vscode.Disposable {
    private readonly listener: vscode.Disposable;
    private asked = 0;
    /** The addresses the context key holds. */
    current: readonly string[] = [];

    constructor(private readonly client: () => ProjectClient | undefined) {
        this.listener = vscode.window.onDidChangeVisibleTextEditors(() => void this.refresh());
    }

    /** Asks again, as another editor is visible or the projects changed. */
    async refresh(): Promise<void> {
        const request = ++this.asked;
        const documents = vscode.window.visibleTextEditors.map((editor) => editor.document);
        const held = await projectMarkdown(this.client(), documents);
        // A later question may have been answered already.
        if (request !== this.asked) return;
        this.current = held;
        await vscode.commands.executeCommand('setContext', PROJECT_MARKDOWN_KEY, held);
    }

    dispose(): void {
        this.listener.dispose();
    }
}
