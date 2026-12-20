# Catch a changed answer in the shop

Order `ord-101` has shipped. If an update marks it as pending, the status is still valid, but the answer to “Which orders are still waiting for payment?” changes. This walkthrough reproduces the [launch demo](../assets/brand/shop-checks.mp4) with the real CLI.

Install Lattice using the [installation guide](10-install-and-distribution.md). The commands below use PowerShell 7 and a checkout of the repository. Python is only needed for the final impact report.

## Run the checks

From the checkout root, create two disposable copies of the shop. You can rerun these steps without modifying the checked-in data.

```powershell
$demo = Join-Path ([System.IO.Path]::GetTempPath()) ("lattice-shop-" + [guid]::NewGuid())
$base = Join-Path $demo 'base'
$candidate = Join-Path $demo 'candidate'
foreach ($project in @($base, $candidate)) {
    New-Item -ItemType Directory -Path $project -Force | Out-Null
    Copy-Item examples/shop/ontology.yaml, examples/shop/competency-questions.json, examples/shop/data -Destination $project -Recurse
}

Push-Location $candidate
lattice check-data
lattice test
Pop-Location
```

You should see `Record data is valid.` and five passing questions. The expected answer for pending orders is one record, `ord-100`.

## Change an answer

```powershell
Push-Location $candidate
lattice add record Order ord-101 --attrs '{"status":"pending"}'
lattice check-data
lattice test
Pop-Location
```

The record still passes validation because `pending` is an allowed status. The question suite exits 1 and shows that `ord-101` unexpectedly appears with `ord-100`. Other questions also fail because the shipped order no longer appears among shipped orders and the pending-order relationship query now sees an extra order.

## See what a reviewer gets

From the checkout root, run the same comparison that the shop runs on pull requests.

```powershell
$binary = (Get-Command lattice -CommandType Application | Select-Object -First 1).Source
python scripts/ontology_impact.py --binary $binary --base $base --candidate $candidate --json (Join-Path $demo 'impact.json')
```

Look for `Candidate record validation` passing and `Base questions on candidate records` failing with questions 1, 2, and 5. The report exits 1 so that this change is visible in CI. The [impact report guide](35-ontology-impact.md) shows how to add the same check to your own project.
