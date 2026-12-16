# Synbad landing page

Preview with `python3 -m http.server 8000 --directory site`, then visit
<http://localhost:8000/>. The local HTML links to the last verified packages.

The [Pages workflow](../.github/workflows/pages.yml) publishes only the
HTML, CSS and two SVGs. Documentation opens as rendered Markdown on GitHub.
The workflow refreshes the five installer URLs from the latest stable GitHub
release on publication, on site changes and on manual runs. If an asset
is missing, the workflow stops before deployment. Check the filenames
against the release when adding a platform or changing package formats.
