#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranExclusionsCours = EcranDeclare(.exclusionsCours) { EcranExclusionsCours(modele: $0.modele) }

/// Discipline (socle 13, D11), miroir de `ExclusionsCours.kt` : les élèves exclus de cours aujourd'hui ; la vie scolaire
/// confirme leur arrivée. Les « pas encore arrivés » sont en premier. Le motif n'est jamais affiché. Lecture directe.
struct EcranExclusionsCours: View {
    let modele: AppModele
    @State private var version = 0
    @State private var choisi: ExclusionCours?
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var info: String?

    var body: some View {
        List {
            if let i = info { Section { Text(i).accessibilityAddTraits(.updatesFrequently) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "exclusions-jour#\(version)", charger: {
                let c = Calendar(identifier: .gregorian).dateComponents([.year, .month, .day], from: Date())
                let jour = String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
                return direct(ExclusionsCours.ordonner(try await modele.client!.exclusionsDuJour(jour)))
            }) { l, recharger in
                Text(ExclusionsCours.resume(l)).font(Academie.police(.subheadline))
                ForEach(l) { e in
                    HStack {
                        Ligne(titre: e.eleveNom + (e.classe.map { " (\($0))" } ?? ""), detail: ExclusionsCours.statut(e) + "\n" + ExclusionsCours.detail(e))
                        if e.arriveeLe == nil {
                            Spacer()
                            Button("Arrivé") { erreur = nil; info = nil; choisi = e; confirmer = true }.buttonStyle(.bordered)
                        }
                    }
                }
                Button("Actualiser") { recharger() }
            }
        }
        .navigationTitle("Exclus de cours")
        .masqueSiCapture()
        .confirmationDialog(choisi.map { ExclusionsCours.question($0.eleveNom) } ?? "", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Confirmer") { if let e = choisi { Task { await arrivee(e) } } }
            Button("Annuler", role: .cancel) {}
        }
    }

    @MainActor
    private func arrivee(_ e: ExclusionCours) async {
        envoi = true
        erreur = nil
        defer { envoi = false; choisi = nil }
        do {
            try await modele.cles.executer(ExclusionsCours.intention(e.punitionId)) { (k: String) in try await modele.client!.confirmerArriveeExclusion(e.punitionId, cle: k) }
            info = "Arrivée de \(e.eleveNom) enregistrée."
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = ExclusionsCours.messageCoupure
            version += 1
        } catch {
            erreur = error.localizedDescription
            version += 1
        }
    }
}
#endif
