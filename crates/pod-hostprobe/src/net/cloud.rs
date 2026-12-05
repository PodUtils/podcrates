//! The cloud whose VM this host is, by the words that the cloud writes into
//! the DMI files of Linux (`/sys/class/dmi/id`). No metadata service is
//! asked: a file names the maker, or the answer is `None`. Each row of
//! [`TABLE`] gives its source.

use std::path::Path;

/// The directory of the DMI files of Linux.
pub const DMI_DIR: &str = "/sys/class/dmi/id";

/// The chassis asset tag of each Azure VM; the VMs of Hyper-V outside Azure
/// have another one.
pub const AZURE_TAG: &str = "7783-7084-3265-9085-8269-3286-77";

/// A cloud that the DMI files name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Cloud {
    Aws,
    Gcp,
    Azure,
    Oci,
    Alibaba,
    DigitalOcean,
    Hetzner,
    Vultr,
    UpCloud,
    Scaleway,
    Akamai,
    Exoscale,
    OpenStack,
}

impl Cloud {
    /// The short name, for a line of a report.
    pub fn name(self) -> &'static str {
        match self {
            Cloud::Aws => "AWS",
            Cloud::Gcp => "GCP",
            Cloud::Azure => "Azure",
            Cloud::Oci => "OCI",
            Cloud::Alibaba => "Alibaba Cloud",
            Cloud::DigitalOcean => "DigitalOcean",
            Cloud::Hetzner => "Hetzner",
            Cloud::Vultr => "Vultr",
            Cloud::UpCloud => "UpCloud",
            Cloud::Scaleway => "Scaleway",
            Cloud::Akamai => "Akamai",
            Cloud::Exoscale => "Exoscale",
            Cloud::OpenStack => "OpenStack",
        }
    }
}

impl std::fmt::Display for Cloud {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// The DMI files that name the maker of a VM, each trimmed; empty where the
/// file is missing or cannot be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dmi {
    pub sys_vendor: String,
    pub product_name: String,
    pub bios_vendor: String,
    pub bios_version: String,
    pub chassis_asset_tag: String,
}

/// A field of [`Dmi`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    SysVendor,
    ProductName,
    BiosVendor,
    BiosVersion,
    ChassisAssetTag,
}

impl Field {
    /// The name of the file in [`DMI_DIR`].
    pub fn file(self) -> &'static str {
        match self {
            Field::SysVendor => "sys_vendor",
            Field::ProductName => "product_name",
            Field::BiosVendor => "bios_vendor",
            Field::BiosVersion => "bios_version",
            Field::ChassisAssetTag => "chassis_asset_tag",
        }
    }
}

/// How a row compares the field with its word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    /// The field is the word.
    Is,
    /// The field starts with the word.
    Prefix,
    /// The field holds the word, with no regard to the case of ASCII.
    HoldsAnyCase,
}

/// One row of [`TABLE`].
#[derive(Debug, Clone, Copy)]
pub struct Row {
    pub field: Field,
    pub how: Match,
    pub word: &'static str,
    pub cloud: Cloud,
    /// Where the row comes from.
    pub source: &'static str,
}

const DS: &str = "cloud-init tools/ds-identify";

/// The rows, in order: the first row that matches gives the cloud. The
/// asset tags come first: they are the most exact words.
pub const TABLE: &[Row] = &[
    row(
        Field::ChassisAssetTag,
        Match::Is,
        "OracleCloud.com",
        Cloud::Oci,
        "cloud-init tools/ds-identify, dscheck_Oracle",
    ),
    row(Field::ChassisAssetTag, Match::Is, AZURE_TAG, Cloud::Azure, "cloud-init tools/ds-identify, is_azure_chassis"),
    // "Amazon EC2" on Nitro; "4.11.amazon" in the BIOS version on Xen.
    row(Field::SysVendor, Match::HoldsAnyCase, "amazon", Cloud::Aws, "AWS EC2 User Guide, identify_ec2_instances"),
    row(Field::BiosVendor, Match::HoldsAnyCase, "amazon", Cloud::Aws, "AWS EC2 User Guide, identify_ec2_instances"),
    row(Field::BiosVersion, Match::HoldsAnyCase, "amazon", Cloud::Aws, "AWS EC2 User Guide, identify_ec2_instances"),
    row(
        Field::ProductName,
        Match::Is,
        "Google Compute Engine",
        Cloud::Gcp,
        "cloud-init tools/ds-identify, dscheck_GCE",
    ),
    row(Field::SysVendor, Match::Is, "Google", Cloud::Gcp, "GCE documentation, the DMI of a VM"),
    row(
        Field::ProductName,
        Match::Is,
        "Alibaba Cloud ECS",
        Cloud::Alibaba,
        "cloud-init tools/ds-identify, dscheck_AliYun",
    ),
    row(Field::SysVendor, Match::Is, "DigitalOcean", Cloud::DigitalOcean, DS),
    row(Field::SysVendor, Match::Is, "Hetzner", Cloud::Hetzner, DS),
    row(Field::SysVendor, Match::Is, "Vultr", Cloud::Vultr, DS),
    row(Field::SysVendor, Match::Is, "UpCloud", Cloud::UpCloud, DS),
    row(Field::SysVendor, Match::Is, "Scaleway", Cloud::Scaleway, DS),
    row(Field::SysVendor, Match::Is, "Linode", Cloud::Akamai, "cloud-init tools/ds-identify, dscheck_Akamai"),
    row(Field::SysVendor, Match::Is, "Akamai", Cloud::Akamai, "cloud-init tools/ds-identify, dscheck_Akamai"),
    row(Field::ProductName, Match::Prefix, "Exoscale", Cloud::Exoscale, DS),
    row(
        Field::ProductName,
        Match::Is,
        "OpenStack Nova",
        Cloud::OpenStack,
        "cloud-init tools/ds-identify, dscheck_OpenStack",
    ),
    row(
        Field::ProductName,
        Match::Is,
        "OpenStack Compute",
        Cloud::OpenStack,
        "cloud-init tools/ds-identify, dscheck_OpenStack",
    ),
];

const fn row(field: Field, how: Match, word: &'static str, cloud: Cloud, source: &'static str) -> Row {
    Row { field, how, word, cloud, source }
}

impl Dmi {
    /// The files of `dir` (normally [`DMI_DIR`]).
    pub fn read(dir: &Path) -> Dmi {
        let read =
            |f: Field| std::fs::read_to_string(dir.join(f.file())).map(|t| t.trim().to_string()).unwrap_or_default();
        Dmi {
            sys_vendor: read(Field::SysVendor),
            product_name: read(Field::ProductName),
            bios_vendor: read(Field::BiosVendor),
            bios_version: read(Field::BiosVersion),
            chassis_asset_tag: read(Field::ChassisAssetTag),
        }
    }

    pub fn get(&self, field: Field) -> &str {
        match field {
            Field::SysVendor => &self.sys_vendor,
            Field::ProductName => &self.product_name,
            Field::BiosVendor => &self.bios_vendor,
            Field::BiosVersion => &self.bios_version,
            Field::ChassisAssetTag => &self.chassis_asset_tag,
        }
    }

    /// The first row of [`TABLE`] that matches, if one does.
    pub fn row(&self) -> Option<&'static Row> {
        TABLE.iter().find(|r| {
            let value = self.get(r.field);
            match r.how {
                Match::Is => value == r.word,
                Match::Prefix => value.starts_with(r.word),
                Match::HoldsAnyCase => value.to_ascii_lowercase().contains(r.word),
            }
        })
    }

    /// The cloud that these files name, if one.
    pub fn cloud(&self) -> Option<Cloud> {
        self.row().map(|r| r.cloud)
    }
}

/// The cloud that the DMI files of `dir` name (normally [`DMI_DIR`]).
pub fn cloud(dir: &Path) -> Option<Cloud> {
    Dmi::read(dir).cloud()
}
