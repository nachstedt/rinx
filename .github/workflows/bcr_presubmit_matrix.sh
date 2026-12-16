#!/usr/bin/env bash
#
# Prints the GitHub Actions matrix that replays the Bazel Central Registry's
# presubmit (`.bcr/presubmit.yml`) in CI, so a release never learns of a
# failure from the registry first.
#
# One entry per platform and Bazel version, each carrying the shell commands of
# every presubmit task that runs there, and the GitHub runner and container
# image standing in for the registry's platform. Exactly one entry per runner
# has `save_cache` set: the jobs on one runner share a repository cache, and
# only that job saves it. The Linux platforms run in
# the registry's own images (gcr.io/bazel-public/*, built from
# bazelbuild/continuous-integration's buildkite/docker): GitHub's runners have
# what those lack, such as the system fonts PlantUML needs (#457).
#
# Fails, rather than skipping, on a platform it has no runner for, and on a
# presubmit that does not test the oldest Bazel `bazel_compatibility` admits.
#
# The macOS platforms are left out unless RINX_CI_MACOS is `true`: ci.yml sets
# it from its `macos` input, which only the nightly run and a release turn on.
#
# Called by ci.yml's `bcr-presubmit-matrix` job. Needs yq (mikefarah, v4) and
# jq, both preinstalled on GitHub's Ubuntu runners. Runnable locally from the
# repository root: `.github/workflows/bcr_presubmit_matrix.sh | jq`.

set -o errexit -o nounset -o pipefail

fail() {
  echo "bcr_presubmit_matrix: $*" >&2
  exit 1
}

# `bazel_compatibility = [">=8.7.0"]` in MODULE.bazel: the oldest Bazel rinx
# promises to work with, which only a pinned version in the matrix tests (a
# `8.x` entry follows the newest 8 release).
min_bazel=$(sed -n 's/^ *bazel_compatibility = \[">=\([0-9.]*\)"\],$/\1/p' MODULE.bazel)
[[ -n "$min_bazel" ]] || fail "found no bazel_compatibility = [\">=X.Y.Z\"] in MODULE.bazel"

yq -o=json .bcr/presubmit.yml | jq --compact-output --arg min_bazel "$min_bazel" \
  --argjson macos "$([[ "${RINX_CI_MACOS:-}" == true ]] && echo true || echo false)" '
  # The GitHub runner, and the container image if any, standing in for a
  # registry platform (the platform names of bazelbuild/continuous-integration
  # buildkite/bazelci.py). `macos` is the Intel queue.
  def runner($platform):
    {
      "debian13":    {runner: "ubuntu-latest",  container: "gcr.io/bazel-public/debian13"},
      "ubuntu2204":  {runner: "ubuntu-latest",  container: "gcr.io/bazel-public/ubuntu2204"},
      "ubuntu2404":  {runner: "ubuntu-latest",  container: "gcr.io/bazel-public/ubuntu2404"},
      "macos":       {runner: "macos-15-intel", container: ""},
      "macos_arm64": {runner: "macos-latest",   container: ""}
    }[$platform]
    // error("no GitHub runner known for the registry platform \($platform): add one to bcr_presubmit_matrix.sh");

  # A task field is either `${{ platform }}`/`${{ bazel }}`, taking every value
  # of its section matrix, or one literal value.
  def values($field; $matrix):
    if $field | test("^\\$\\{\\{ *[a-z_]+ *\\}\\}$")
    then $matrix[$field | capture("\\{\\{ *(?<name>[a-z_]+)").name]
    else [$field]
    end;

  # A task as the commands running it. Tasks outside `bcr_test_module` run in
  # the registry in an empty module depending on rinx, which the smoke module
  # also is.
  def commands($dir):
    [ "cd \($dir | @sh)",
      (select((.build_targets // []) != []) | "bazel build -- \(.build_targets | @sh)"),
      (select((.test_targets // []) != []) | "bazel test -- \(.test_targets | @sh)") ]
    | join(" && ")
    | "(\(.))";

  def runs($section; $dir):
    $section.matrix as $matrix
    | $section.tasks // {} | to_entries[] | .value
    | values(.platform; $matrix)[] as $platform
    | values(.bazel; $matrix)[] as $bazel
    | {platform: $platform, bazel: $bazel, script: commands($dir)};

  [ runs(.; "e2e/smoke"),
    (.bcr_test_module | select(. != null) | runs(.; .module_path)) ]
  | if any(.bazel == $min_bazel) then .
    else error("the presubmit never tests Bazel \($min_bazel), the oldest MODULE.bazel admits: add it to the bazel matrices in .bcr/presubmit.yml")
    end
  | group_by([.platform, .bazel])
  | map({platform: .[0].platform, bazel: .[0].bazel, script: (map(.script) | join(" && "))}
        + runner(.[0].platform))
  | map(select($macos or (.runner | startswith("macos") | not)))
  | group_by(.runner)
  | map((.[0].save_cache = true) | map(.save_cache //= false))
  | flatten
  | {include: .}
'
