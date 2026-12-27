#if os(iOS)
import AVFoundation
import ScolIACore
import SwiftUI

let ecranCdiRecolement = EcranDeclare(.cdiRecolement) { EcranCdiRecolement(modele: $0.modele) }

/// Récolement au scanner (socle 45, BIB9), miroir de `CdiRecolement.kt`. Ouvrir et clore une campagne : web.
struct EcranCdiRecolement: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "recolements", charger: {
                Lecture(valeur: try await modele.client!.recolementsCdi(), horsLigne: false, horodatage: Date())
            }) { l, _ in
                let ouvertes = RecolementCdiRegles.ouvertes(l)
                if ouvertes.isEmpty { Text("Aucune campagne ouverte. Elle s'ouvre sur le web.") }
                ForEach(ouvertes) { c in
                    NavigationLink {
                        ScanCampagneCdi(modele: modele, depart: c)
                    } label: {
                        Ligne(titre: c.libelle, detail: "\(c.scannes) scannés")
                    }
                    .accessibilityIdentifier("campagne-\(c.id)")
                }
            }
        }
        .navigationTitle("Inventaire du CDI")
    }
}

private struct ScanCampagneCdi: View {
    let modele: AppModele
    @State private var campagne: RecolementCdi
    @State private var saisie = ""
    @State private var info: String?
    @State private var erreur: String?
    @State private var bilan: BilanRecolementCdi?
    @State private var occupe = false
    @State private var scanner = false

    init(modele: AppModele, depart: RecolementCdi) {
        self.modele = modele
        _campagne = State(initialValue: depart)
    }

    private static let formats: [AVMetadataObject.ObjectType] = [.code128, .code39, .ean13, .qr]

    var body: some View {
        List {
            Section {
                Text("\(campagne.scannes) exemplaires scannés").accessibilityIdentifier("recolement-compte")
                if let info { Text(info).accessibilityIdentifier("recolement-info") }
                if let erreur { MessageErreur(texte: erreur) }
                Button("Scanner") { scanner = true }
                    .disabled(occupe)
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("recolement-scanner")
                TextField("Ou saisissez le code-barres", text: $saisie)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .accessibilityIdentifier("recolement-saisie")
                Button("Valider le code") {
                    let c = saisie
                    saisie = ""
                    traiter(c)
                }
                .disabled(occupe || saisie.trimmingCharacters(in: .whitespaces).isEmpty)
                .frame(minHeight: 44)
                .accessibilityIdentifier("recolement-valider")
                Button("Voir le bilan") {
                    agir { bilan = try await modele.client!.bilanRecolementCdi(campagne.id) }
                }
                .disabled(occupe)
                .frame(minHeight: 44)
                .accessibilityIdentifier("recolement-bilan")
            }
            if let b = bilan {
                Section("Bilan") { Text(RecolementCdiRegles.resume(b)) }
                lignes("Manquants", b.manquants)
                lignes("Prêtés mais présents", b.enPretMaisPresents)
                lignes("Mal rangés", b.malRanges)
                if !b.inconnus.isEmpty {
                    Section("Codes inconnus (\(b.inconnus.count))") {
                        Text(b.inconnus.prefix(50).joined(separator: ", "))
                    }
                }
            }
            Text("La clôture et la déclaration des pertes se font sur le web.").font(.footnote)
        }
        .navigationTitle(campagne.libelle)
        .sheet(isPresented: $scanner) {
            ScannerQR(consigne: "Caméra : visez le code-barres de l'exemplaire", formats: Self.formats) { code in
                scanner = false
                traiter(code)
            }
            .ignoresSafeArea()
        }
    }

    /// Les 50 premières lignes seulement : le bilan complet se lit sur le web.
    @ViewBuilder
    private func lignes(_ titre: String, _ l: [LigneRecolementCdi]) -> some View {
        if !l.isEmpty {
            Section(titre) {
                ForEach(Array(l.prefix(50).enumerated()), id: \.offset) { _, x in
                    Ligne(titre: RecolementCdiRegles.libelleLigne(x), detail: x.codeBarres)
                }
            }
        }
    }

    private func agir(_ travail: @escaping @MainActor () async throws -> Void) {
        occupe = true
        info = nil
        erreur = nil
        Task { @MainActor in
            defer { occupe = false }
            do {
                try await travail()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch is CancellationError {
                return
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    private func traiter(_ lu: String) {
        guard let code = RecolementCdiRegles.code(lu) else {
            erreur = "Code illisible : recommencez ou saisissez-le à la main."
            return
        }
        let id = campagne.id
        agir {
            campagne = try await modele.cles.executer(RecolementCdiRegles.intentionScan(id, code)) { k in
                try await modele.client!.scannerRecolementCdi(id, code, cle: k)
            }
            bilan = nil
            info = "Compté : \(code)"
        }
    }
}
#endif
