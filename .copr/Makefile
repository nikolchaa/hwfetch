# COPR runs `make srpm` here to get a source package.
version := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
work := $(shell mktemp -d)

srpm:
	tar -czf $(work)/hwfetch-$(version).tar.gz --exclude=./.git --exclude=./target \
		--transform 's,^\.,hwfetch-$(version),' .
	sed 's/^Version:.*/Version:        $(version)/' $(spec) > $(work)/hwfetch.spec
	rpmbuild -bs --define '_sourcedir $(work)' --define '_srcrpmdir $(outdir)' $(work)/hwfetch.spec
