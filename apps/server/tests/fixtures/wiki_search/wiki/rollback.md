# Rollback

When a release breaks production, return to the previous tag:

    scripts/rollback.sh v1.4.2

The script redeploys the older build and keeps the broken one for later study. Post in #incidents
when you start and when you finish.
