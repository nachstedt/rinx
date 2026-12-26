-- rinx's language server for reStructuredText and MyST Markdown, in Neovim 0.11 or later.
vim.lsp.config('rinx', {
  cmd = { 'rinx', 'lsp' },
  filetypes = { 'rst', 'markdown' },
  root_dir = function(buffer, start)
    local sphinx = vim.fs.root(buffer, 'conf.py')
    -- Markdown outside a Sphinx project, such as a README, starts no server.
    if sphinx or vim.bo[buffer].filetype == 'rst' then
      start(sphinx or vim.fs.root(buffer, { 'MODULE.bazel', '.git' }))
    end
  end,
})
vim.lsp.enable('rinx')

-- Colours the names rinx marks — directives, options, roles, references,
-- substitutions — like their nearest kin, unless the colour scheme says otherwise.
for kind, group in pairs({
  directive = '@keyword',
  option = '@property',
  role = '@function',
  reference = '@markup.link',
  substitution = '@variable',
}) do
  vim.api.nvim_set_hl(0, '@lsp.type.' .. kind, { link = group, default = true })
end
