# Copr runs this as root in a throw-away system to get the source package.
srpm:
	dnf -y install git cargo xz rpm-build
	dist/rpm/source.sh "$(outdir)"
