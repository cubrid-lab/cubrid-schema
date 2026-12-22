# Working on cubrid-schema

Read the PRD, roadmap and local contributor guide before changing behavior. Implementation follows the roadmap order; each work item lands in its own pull request. Run the offline checks in [docs/DEVELOPMENT_SETUP.md](docs/DEVELOPMENT_SETUP.md) before pushing, and the live checks when catalog queries change. Preserve the project boundary: No automatic migration, change application or cross-DBMS conversion. Advanced object families require separate evidence.

Use original fixtures based on versioned CUBRID documentation or observed disposable-instance behavior. Record source revision, privilege context and the smallest check covering the changed contract. Separate executed checks from expected outcomes. Keep compatibility statements within the evidence matrix.

Apply the [organization PR review standard](https://github.com/cubrid-lab/.github/blob/main/docs/PR_REVIEW_STANDARD.md). Check the current head, applicable checks and outstanding reviews. Obtain independent review for public APIs, library code, release notes and delivery workflows. Resolve review comments before merge.
