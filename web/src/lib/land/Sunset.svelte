<!-- Three flat bands, a disc, the ground. The page it is on says how big, in --g, --r, --sx and --up. -->
<div class="sunset" aria-hidden="true"><i class="b1"></i><i class="b2"></i><i class="b3"></i><i class="sun"></i><i class="gr"></i></div>

<style>
	.sunset {
		position: absolute;
		inset: auto 0 0 0;
		pointer-events: none;
	}

	i {
		display: block;
		transition: background-color 0.6s;
	}

	.b1 {
		height: 9svh;
		background: var(--s1);
	}

	.b2 {
		height: 7svh;
		background: var(--s2);
	}

	.b3 {
		height: 6svh;
		background: var(--s3);
	}

	.gr {
		position: relative;
		height: var(--g);
		background: var(--ground, var(--base));
	}

	.sun {
		position: absolute;
		left: calc(var(--sx, 50%) - var(--r));
		bottom: calc(var(--g) - var(--r) + var(--up, 0px));
		width: calc(var(--r) * 2);
		height: calc(var(--r) * 2);
		border-radius: 50%;
		background: var(--ink);
	}
</style>
