#if os(iOS)
import ScolIACore
import SwiftUI

let ecranReunions = EcranDeclare(.reunions) { EcranReunions(modele: $0.modele) }

/// Mes réunions (socle 19, AG7), miroir de `Reunions.kt`. Lecture directe ; seule la signature de présence écrit (confirmée).
struct EcranReunions: View {
    let modele: AppModele
    @State private var version = 0

    var body: some View {
        Form {
            Button("Actualiser") { version += 1 }
            Chargeur(modele: modele, cle: "reunions-\(version)", charger: {
                Lecture(valeur: try await modele.client!.mesReunions().reunions, horsLigne: false, horodatage: Date())
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune réunion.") }
                ForEach(liste) { r in
                    NavigationLink {
                        DetailReunion(modele: modele, id: r.id)
                    } label: {
                        VStack(alignment: .leading) {
                            Text(r.titre).bold()
                            Text(Reunions.quand(r.jour, r.heureDebut))
                            Text("\(Reunions.libelleType(r.typeReunion)) · \(Reunions.libelleEtat(r.etat))").font(.subheadline)
                        }
                    }
                }
            }
        }
        .navigationTitle("Mes réunions")
        .masqueSiCapture()
    }
}

private struct DetailReunion: View {
    let modele: AppModele
    let id: String
    @State private var version = 0
    @State private var envoi = false
    @State private var erreur: String?
    @State private var confirmer = false

    var body: some View {
        Form {
            if let e = erreur { MessageErreur(texte: e) }
            Chargeur(modele: modele, cle: "reunion-\(id)-\(version)", charger: {
                Lecture(valeur: try await modele.client!.reunion(id), horsLigne: false, horodatage: Date())
            }) { d, _ in
                Section(d.titre) {
                    Text(Reunions.quand(d.jour, d.heureDebut, d.heureFin))
                    Text(Reunions.libelleType(d.typeReunion))
                    if let l = d.lieu { Text("Lieu : \(l)") }
                    if let n = d.organisateurNom { Text("Organisée par \(n)") }
                    if let n = d.secretaireNom { Text("Secrétaire de séance : \(n)") }
                    if d.statutEvenement == "annule" { Text("Annulée" + (d.motifAnnulation.map { " : \($0)" } ?? "")) }
                    if let c = Reunions.convocation(d) { Text(c) }
                    if let p = d.maPresence { Text("Ma présence : \(Reunions.libellePresence(p))") }
                    if Reunions.peutSigner(d) {
                        Button("Signer ma présence") { confirmer = true }.disabled(envoi)
                    }
                }
                Section("Ordre du jour") {
                    if d.points.isEmpty { Text("Pas encore d'ordre du jour.") }
                    ForEach(Array(d.points.enumerated()), id: \.offset) { i, p in
                        Text("\(i + 1). \(Reunions.point(p))")
                    }
                }
                Section("Compte rendu") {
                    Text(Reunions.compteRenduDiffuse(d) ?? "Pas encore diffusé.")
                }
            }
        }
        .navigationTitle("Réunion")
        .masqueSiCapture()
        .confirmationDialog("Signer votre présence ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Signer") { signer() }
            Button("Retour", role: .cancel) {}
        }
    }

    private func signer() {
        Task { @MainActor in
            envoi = true
            erreur = nil
            defer { envoi = false }
            do {
                try await modele.cles.executer("reunion-emarger:\(id)") { (k: String) in
                    try await modele.client!.emargerReunion(id, cle: k)
                }
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : la signature n'est peut-être pas passée. Actualisez avant de recommencer."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
