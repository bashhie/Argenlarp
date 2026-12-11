//! Package URLs and SHA-256 pins adapted from skuza-oss/vodka launcher,
//! 8c515cb / 4cfce85, GPL-3.0-or-later. Files are fetched from their publishers.
pub struct Member {
    pub name: &'static str,
    pub source: &'static str,
    pub sha256: &'static str,
}
pub enum Source {
    Files(&'static str),
    Archive(&'static str, Option<&'static str>),
}
pub struct Package {
    pub id: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
    pub folder: &'static str,
    pub source: Source,
    pub members: &'static [Member],
    pub compatible: bool,
    pub compatibility: &'static str,
}
pub const PACKAGES: &[Package] = &[
    Package {
        id: "agility",
        title: "Direct3D 12 Agility SDK 1.620.2",
        detail: "Microsoft Direct3D 12 runtime.",
        folder: "D3D12",
        compatible: true,
        compatibility: "Matches Argenlarp's default SDK 620. The runtime selects an OS-compatible SDK at startup.",
        source: Source::Archive(
            "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/1.620.2/microsoft.direct3d.d3d12.1.620.2.nupkg",
            Some("70489669C2BBEAF318B62D72B0AC3E753D521387BFC848C9763791C4E920BFCC"),
        ),
        members: &[
            Member {
                name: "D3D12Core.dll",
                source: "build/native/bin/x64/D3D12Core.dll",
                sha256: "70A6D47D335B4A15180544C01A35B84474522A369DC582D85FE057313A3AEAA0",
            },
            Member {
                name: "LICENSE.txt",
                source: "LICENSE.txt",
                sha256: "c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af",
            },
            Member {
                name: "LICENSE-CODE.txt",
                source: "LICENSE-CODE.txt",
                sha256: "903DF5512F7D02609FED0C780A9B704F5A3EEB6E4D84EBE42A29845C81899A3C",
            },
        ],
    },
    Package {
        id: "sdl",
        title: "SDL3 3.4.20",
        detail: "Window and controller support.",
        folder: "",
        compatible: true,
        compatibility: "Consumed by Argenlarp's existing SDL3 window/input loader.",
        source: Source::Archive(
            "https://github.com/libsdl-org/SDL/releases/download/release-3.4.20/SDL3-3.4.20-win32-x64.zip",
            Some("368BED8B24E44AD9EA372990814F2343FCFB9E468ABB7F8F4A3BC146C7304752"),
        ),
        members: &[
            Member {
                name: "SDL3.dll",
                source: "SDL3.dll",
                sha256: "66844F10251CC1C10619ED5D8E4E3224F564900EE6D69BA87D63DE782ADDAE40",
            },
            Member {
                name: "sdl3-license.txt",
                source: "LICENSE.txt",
                sha256: "1c040b8271b37e5076359f8fd54240e371114112924d2df81ef87c7d6a1dfdfd",
            },
        ],
    },
    Package {
        id: "dlss",
        title: "NVIDIA DLSS 310.9.16",
        detail: "DLSS upscaling for GeForce RTX.",
        folder: "dlss",
        compatible: true,
        compatibility: "Uses LARP_DLSS_PATH. NVIDIA GPU, driver and feature initialization determine availability.",
        source: Source::Files(
            "https://raw.githubusercontent.com/NVIDIA/DLSS/9981c6350dc58c0ce21f024fd65e31e851c31689/lib/Windows_x86_64/rel",
        ),
        members: &[
            Member {
                name: "nvngx_dlss.dll",
                source: "nvngx_dlss.dll",
                sha256: "d00b5b0ab29c3ca101b70c3a5ecb3a01b7ef33766a3383a28a18623083e6123e",
            },
            Member {
                name: "LICENSE.txt",
                source: "../../../LICENSE.txt",
                sha256: "D4216E39EBEF5F9B50A6712EBB37BEEB5379862A67733A9999C651F21592AAF0",
            },
        ],
    },
    Package {
        id: "dlss-g",
        title: "NVIDIA DLSS Frame Generation (NGX)",
        detail: "Frame-generation model for Argenlarp's native NGX backend.",
        folder: "dlss",
        compatible: false,
        compatibility: "Unavailable: VODKA v0.5.4 uses its native Streamline frame-generation integration. Choose the Streamline package.",
        source: Source::Archive(
            "https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/streamline-sdk-v2.14.16.zip",
            Some("32041e51db0cab709a271b72a352281b690c2abbd669a827809401a5dd23956b"),
        ),
        members: &[Member {
            name: "nvngx_dlssg.dll",
            source: "bin/x64/nvngx_dlssg.dll",
            sha256: "8d59d49b36410dd6b62fef2503a5871d347415bd85d943fa0848563a95dd50c7",
        }],
    },
    Package {
        id: "fsr",
        title: "AMD FidelityFX 2.4.0",
        detail: "FSR upscaling and 2× frame generation.",
        folder: "fsr",
        compatible: true,
        compatibility: "Uses LARP_FSR_PATH. FSR 4 is selected only on supported hardware; FSR 3.1 is the fallback.",
        source: Source::Files(
            "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/signedbin",
        ),
        members: &[
            Member {
                name: "amd_fidelityfx_loader_dx12.dll",
                source: "amd_fidelityfx_loader_dx12.dll",
                sha256: "e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb",
            },
            Member {
                name: "amd_fidelityfx_upscaler_dx12.dll",
                source: "amd_fidelityfx_upscaler_dx12.dll",
                sha256: "aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace",
            },
            Member {
                name: "amd_fidelityfx_framegeneration_dx12.dll",
                source: "amd_fidelityfx_framegeneration_dx12.dll",
                sha256: "e6843252f58b0341a0d80f6a20bc0d840643ee95bc48c22cac08745344577bb6",
            },
            Member {
                name: "LICENSE.md",
                source: "../docs/license.md",
                sha256: "32357259B965D6A8001E9E508BA60EDA6034027C5923A7D226FFBAFF813C2BFB",
            },
        ],
    },
    Package {
        id: "streamline",
        title: "NVIDIA Streamline 2.14.16",
        detail: "DLSS frame generation and Reflex.",
        folder: "streamline",
        compatible: true,
        compatibility: "Select Streamline in DLSS generation backend. Installed libraries do not guarantee GPU support.",
        source: Source::Archive(
            "https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/streamline-sdk-v2.14.16.zip",
            Some("32041e51db0cab709a271b72a352281b690c2abbd669a827809401a5dd23956b"),
        ),
        members: &[
            Member {
                name: "sl.interposer.dll",
                source: "bin/x64/sl.interposer.dll",
                sha256: "b1d7395aebd7b9722841d64dcf7433680020b6a8e421f851c16d5ba0c2182edf",
            },
            Member {
                name: "sl.common.dll",
                source: "bin/x64/sl.common.dll",
                sha256: "38eea3b4209afc455636ea372b5933d65fcc13becec6c84d101dcfc4d8648f75",
            },
            Member {
                name: "sl.dlss_g.dll",
                source: "bin/x64/sl.dlss_g.dll",
                sha256: "3ed9538df724993bea8a050195a6a78b9c8c8a566d5b05ade477aab3c390e90f",
            },
            Member {
                name: "sl.reflex.dll",
                source: "bin/x64/sl.reflex.dll",
                sha256: "443577e869352436ff7ec8f4d9c90418d3e95368436ce219261e0f4f07a38122",
            },
            Member {
                name: "sl.pcl.dll",
                source: "bin/x64/sl.pcl.dll",
                sha256: "5698c38e722318681f215c9fe68e45b9bedd51378acc699d8eee26e961e57770",
            },
            Member {
                name: "nvngx_dlssg.dll",
                source: "bin/x64/nvngx_dlssg.dll",
                sha256: "8d59d49b36410dd6b62fef2503a5871d347415bd85d943fa0848563a95dd50c7",
            },
            Member {
                name: "license.txt",
                source: "license.txt",
                sha256: "7B6F23E7D6F3AD6292F9308D2B42CDC3D82AE4E9B2ABB55F230279D83BEDD43D",
            },
            Member {
                name: "3rd-party-licenses.md",
                source: "3rd-party-licenses.md",
                sha256: "CB251639994465F31D2178C16ACEDF1FF4F9CEF1C370A09782ED36D4C86C1DCA",
            },
            Member {
                name: "nvngx_dlss.license.txt",
                source: "bin/x64/nvngx_dlss.license.txt",
                sha256: "3027F23CA5A46DD9CB8183FBD522983A86F64D7DAAC5982912BF9F214671F294",
            },
            Member {
                name: "reflex.license.txt",
                source: "bin/x64/reflex.license.txt",
                sha256: "EBF83C07FB3B2939908C3795D887AFDE3161C89A28BA391724EFC784CE1BDABE",
            },
        ],
    },
    Package {
        id: "mfg",
        title: "Universal MFG-Unlocker 1.7.3",
        detail: "External MFG package from dashdogy/MFG-Unlocker.",
        folder: "mfg",
        compatible: false,
        compatibility: "Unavailable in the non-invasive integration: external MFG DLL loading is not enabled.",
        source: Source::Archive(
            "https://github.com/dashdogy/MFG-Unlocker/releases/download/v1.7.3/MFGUnlocker-v1.7.3.zip",
            Some("004a22747fd00aa0ea906b5d9a6f2f7ef35578631b7f3849da73cba811cd1222"),
        ),
        members: &[Member {
            name: "MFGUnlocker.dll",
            source: "MFGUnlocker.dll",
            sha256: "ae31d1d40ad47c017e7a61c94b40ee828475ebc544bf4a84711c70b7fa46db7c",
        }],
    },
    Package {
        id: "dlss-rr",
        title: "NVIDIA DLSS Ray Reconstruction 310.9.16",
        detail: "DLSS Ray Reconstruction runtime package.",
        folder: "dlss",
        compatible: true,
        compatibility: "Native VODKA Ray Reconstruction. Requires DLSS SR, compatible hardware and initialization; library presence does not establish activity.",
        source: Source::Files(
            "https://raw.githubusercontent.com/NVIDIA/DLSS/9981c6350dc58c0ce21f024fd65e31e851c31689/lib/Windows_x86_64/rel",
        ),
        members: &[Member {
            name: "nvngx_dlssd.dll",
            source: "nvngx_dlssd.dll",
            sha256: "b49435ae346f227feafe7bbe937d88277ea0ee7323975ec06488f377fdb46cee",
        }],
    },
    Package {
        id: "dlss-int8",
        title: "DLSS INT8 Accelerator 0.4.3-bugfix2",
        detail: "Optional RTX 20/30 precision runtime package.",
        folder: "dlss-int8",
        compatible: false,
        compatibility: "BLOCKED: Argenlarp has no INT8 loader or precision selector; this package is excluded from downloads.",
        source: Source::Archive(
            "https://github.com/sdli1995/dlssg_for_sm86/releases/download/0.4.3-bugfix2/dlssg-release-0.4.3-bugfix2-x64.zip",
            Some("032735c063d372d52961ca4583d449fa2f800be74d5d6373da3ee9b574bc0860"),
        ),
        members: &[
            Member {
                name: "dlssg_sm86.dll",
                source: "version.dll",
                sha256: "898190fe1521027cd6b3a2a881a2558a993be7dbf9c94ec90c6128e36f634a56",
            },
            Member {
                name: "dlssg_sm86/backend/sm86_backend.dll",
                source: "dlssg_sm86/backend/sm86_backend.dll",
                sha256: "2e73ff16db16cf75bd9aecfdbe918520c112db4595572602bab0be311e472fdb",
            },
            Member {
                name: "dlssg_sm86/kernels/fg_kernels.dll",
                source: "dlssg_sm86/kernels/fg_kernels.dll",
                sha256: "1b98a185873edefbfac0fbc2874b1da85289b84c963d340f87c7cc5e7eaff7b3",
            },
            Member {
                name: "dlssg_sm86/runtime/nvngx_dlssg.dll",
                source: "dlssg_sm86/runtime/nvngx_dlssg.dll",
                sha256: "cadee1aa6db3907babdc3285da2aebc4553d92b89c38ba3eae8abd8bba1bea72",
            },
            Member {
                name: "dlssg_sm86/sr/nvngx_dlss.dll",
                source: "dlssg_sm86/sr/nvngx_dlss.dll",
                sha256: "858ccff96360c3098db9264cd6f13d04a027e09b6ce7ad5bbc297570e824b4f2",
            },
            Member {
                name: "dlssg_sm86/sr/sr_kernels.dll",
                source: "dlssg_sm86/sr/sr_kernels.dll",
                sha256: "da77fb2ee39137145545511b68a179c85942b32615ddc615dcc4807a9c48801c",
            },
            Member {
                name: "dlssg_sm86/rr/nvngx_dlssd.dll",
                source: "dlssg_sm86/rr/nvngx_dlssd.dll",
                sha256: "8be37e0da7a04852a84e45315f7d231ca59a3c3c71f6b4ea9680e883966b3cbf",
            },
            Member {
                name: "dlssg_sm86/rr/rr_kernels.dll",
                source: "dlssg_sm86/rr/rr_kernels.dll",
                sha256: "66450c1e516c8341323adb95eb4b872b8165ee6bec0edc0c7919368c94d4cc7a",
            },
            Member {
                name: "THIRD_PARTY_NOTICES.txt",
                source: "THIRD_PARTY_NOTICES.txt",
                sha256: "4963071aad4988b4b2323a35eb36ae0fbb23faba3d50be03cf0d85313f5206b9",
            },
        ],
    },
];
