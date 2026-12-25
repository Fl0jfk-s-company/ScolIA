#if os(iOS)
import PDFKit
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Déclaration de l'écran du module « Mon BTS » (une ligne dans `RegistreEcrans`).
let ecranMonBts = EcranDeclare(.monBts) { EcranMonBts(modele: $0.modele) }

/// Mon BTS (socle 51, PBA3-b), miroir de `Bts.kt`. Lecture seule ; aucun cache hors ligne.
struct EcranMonBts: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "mon-bts", charger: { direct(try await modele.client!.monBts()) }) { dossiers, _ in
                if dossiers.isEmpty { Section { Text("Pas de dossier d'examen BTS pour le moment.") } }
                ForEach(dossiers) { d in DossierVue(modele: modele, d: d) }
            }
        }
        .navigationTitle("Mon BTS")
        .masqueSiCapture()
    }
}

private struct DossierVue: View {
    let modele: AppModele
    let d: DossierBts

    var body: some View {
        Section(MonBts.titre(d)) {
            Text(MonBts.sousTitre(d)).foregroundStyle(.secondary)
            ForEach(Array(d.modes.enumerated()), id: \.offset) { _, e in
                Ligne(titre: "\(e.epreuveCode) \(e.libelle)", detail: MonBts.libelleMode(e.mode))
            }
        }
        if !d.ccfAVenir.isEmpty {
            Section("Prochaines situations de CCF") {
                ForEach(Array(d.ccfAVenir.enumerated()), id: \.offset) { _, c in Ligne(titre: c.libelle, detail: MonBts.moment(c.prevueLe)) }
            }
        }
        Section(MonBts.libelleCredits(d.totalCredits)) {
            ForEach(Array(d.credits.enumerated()), id: \.offset) { _, c in
                Ligne(titre: "\(c.uniteCode) \(c.libelle)", detail: c.acquis ? "\(c.credits) crédits" : "retiré")
            }
            ForEach(d.attestations) { a in
                NavigationLink {
                    VisionneuseAttestation(modele: modele, id: a.id)
                } label: {
                    Ligne(titre: "Attestation du \(MonBts.jour(a.delivreeLe))", detail: "\(a.totalCredits) crédits" + (a.remplacee ? " · remplacée" : ""))
                }
            }
        }
        if !d.benefices.isEmpty {
            Section("Notes conservées") {
                ForEach(Array(d.benefices.enumerated()), id: \.offset) { _, b in
                    Ligne(titre: b.epreuveCode, detail: "\(MonBts.centiemes(b.noteCentiemes)) (session \(b.valableJusquSession))" + (b.renonceLe != nil ? " · renoncée" : ""))
                }
            }
        }
        if !d.stages.isEmpty {
            Section("Stages prévus") {
                ForEach(Array(d.stages.enumerated()), id: \.offset) { _, s in
                    Ligne(titre: s.libelle, detail: "du \(MonBts.jour(s.du)) au \(MonBts.jour(s.au))")
                }
            }
        }
    }
}

private struct VisionneuseAttestation: View {
    let modele: AppModele
    let id: String
    @State private var pdf: PDFDocument?
    @State private var erreur: String?

    var body: some View {
        Group {
            if let p = pdf {
                VueSurPdf(document: p)
            } else if let e = erreur {
                Form { MessageErreur(texte: e) }
            } else {
                ProgressView("Ouverture de l'attestation…")
            }
        }
        .navigationTitle("Attestation de BTS")
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .task { await charger() }
    }

    @MainActor
    private func charger() async {
        guard let client = modele.client else { return }
        do {
            let octets = try await client.attestationBtsPdf(id)
            guard let d = PDFDocument(data: octets) else { erreur = "Attestation illisible."; return }
            pdf = d
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            if Task.isCancelled || error is CancellationError { return }
            erreur = error.localizedDescription
        }
    }
}
#endif
