# Release builds are stripped, so there is nothing to put in a debug package.
%global debug_package %{nil}

Name:           hwfetch
# Filled in from Cargo.toml.
Version:        0
Release:        1%{?dist}
Summary:        Fast, fully configurable system fetch tool
License:        MIT
URL:            https://github.com/nikolchaa/hwfetch
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  cargo >= 1.95
BuildRequires:  gcc

%description
Shows your system, hardware and desktop next to a logo, in a few milliseconds.

%prep
%autosetup

%build
cargo build --release --locked

%install
install -Dpm755 target/release/%{name} -t %{buildroot}%{_bindir}
install -Dpm644 man/%{name}.1 -t %{buildroot}%{_mandir}/man1
install -Dpm644 completions/%{name}.bash %{buildroot}%{bash_completions_dir}/%{name}
install -Dpm644 completions/_%{name} -t %{buildroot}%{zsh_completions_dir}
install -Dpm644 completions/%{name}.fish -t %{buildroot}%{fish_completions_dir}

%files
%license LICENSE
%doc README.md docs
%{_bindir}/%{name}
%{_mandir}/man1/%{name}.1*
%{bash_completions_dir}/%{name}
%{zsh_completions_dir}/_%{name}
%{fish_completions_dir}/%{name}.fish
