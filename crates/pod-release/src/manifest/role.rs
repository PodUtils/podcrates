#[cfg(doc)]
use super::Entry;
use serde::Deserialize;

/// The role of a file of the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The boot image, or the program of a User-Mode Linux target.
    Kernel,
    /// The `vmlinux` beside the boot image.
    KernelElf,
    Kconfig,
    /// A `.deb` package.
    Package,
    Buildinfo,
    /// The numbers of the boot of a User-Mode Linux target (`bench.txt`).
    Bench,
    /// A static library (`liblkl.a`).
    Library,
    /// An archive of headers.
    Headers,
    /// A `.tar.gz` of static executables of a build ([`Entry::members`]).
    Binary,
    /// The firmware archive of QEMU.
    Data,
    /// A text file of the inputs of the link of a build.
    Components,
    /// A text file of the objects that the link of a build took.
    Linked,
    /// A source archive, its signature, or a patch of a variant.
    Source,
    /// The OCI image as a tar archive.
    OciArchive,
    /// The root file system as EROFS.
    Erofs,
    /// The root file system as an ext4 file in zstd.
    Ext4Zst,
    /// The list of the packages of an image.
    Packages,
    /// The result of one rung that checked an image.
    Rung,
    #[cfg_attr(any(test, feature = "schema"), schemars(skip))]
    ModulesBuiltin,
    #[cfg_attr(any(test, feature = "schema"), schemars(skip))]
    ErofsKwroot,
    #[cfg_attr(any(test, feature = "schema"), schemars(skip))]
    KwrootDescriptor,
    #[cfg_attr(any(test, feature = "schema"), schemars(skip))]
    KernelWasm64,
    #[cfg_attr(any(test, feature = "schema"), schemars(skip))]
    KconfigSmp,
    #[cfg_attr(any(test, feature = "schema"), schemars(skip))]
    Distros,
    #[cfg_attr(any(test, feature = "schema"), schemars(skip))]
    DistroImage,
    #[cfg_attr(any(test, feature = "schema"), schemars(skip))]
    Sdk,
    #[cfg_attr(any(test, feature = "schema"), schemars(skip))]
    Smoke,
}

impl Role {
    /// `true` for a role of the manifest of a build.
    pub fn of_build(self) -> bool {
        matches!(self, Role::Binary | Role::Data | Role::Components | Role::Linked | Role::Source | Role::Buildinfo)
    }

    /// `true` for a role of the manifest of a kernel.
    pub fn of_kernel(self) -> bool {
        matches!(
            self,
            Role::Kernel
                | Role::KernelElf
                | Role::Kconfig
                | Role::Package
                | Role::Buildinfo
                | Role::Bench
                | Role::Library
                | Role::Headers
                | Role::ModulesBuiltin
        )
    }

    /// `true` for a role of the manifest of an image.
    pub fn of_image(self) -> bool {
        matches!(
            self,
            Role::OciArchive
                | Role::Erofs
                | Role::Ext4Zst
                | Role::ErofsKwroot
                | Role::KwrootDescriptor
                | Role::Packages
                | Role::Buildinfo
                | Role::Rung
        )
    }

    /// `true` for a role of the manifest of a set: a kernel or an image.
    pub fn of_set(self) -> bool {
        matches!(self, Role::Kernel | Role::Erofs | Role::Ext4Zst)
    }
}
