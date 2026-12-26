# COPR runs `make -f .copr/Makefile srpm outdir=…` (source type SCM, method make_srpm).
# Works from the last commit, so it does not need a published release.

spec    := packaging/fedora/vetrata.spec
version := $(shell sed -n 's/^Version: *//p' $(spec))
name    := vetrata-$(version)
outdir  ?= $(CURDIR)
work    := $(shell mktemp -d)
git     := git -c safe.directory=$(CURDIR)

.PHONY: srpm deps

deps:
	dnf -y install cargo cargo-vendor-filterer git-core rpm-build xz

srpm: deps
	$(git) archive --prefix=$(name)/ -o $(work)/$(name).tar.gz HEAD
	tar -C $(work) -xf $(work)/$(name).tar.gz
	cd $(work)/$(name) && cargo vendor-filterer --versioned-dirs \
	  --platform=x86_64-unknown-linux-gnu --platform=aarch64-unknown-linux-gnu vendor
	tar -C $(work)/$(name) --sort=name --owner=0 --group=0 -cJf $(work)/$(name)-vendor.tar.xz vendor
	rpmbuild -bs --define "_sourcedir $(work)" --define "_srcrpmdir $(outdir)" $(spec)
	rm -rf $(work)
