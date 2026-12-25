#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Déclaration de l'écran « Visites et rendez-vous » (une ligne dans `RegistreEcrans`).
let ecranAccueilVisites = EcranDeclare(.accueilVisites) { EcranAccueilVisites(modele: $0.modele) }

private struct JourPo { let planning: PlanningPo? }
private struct ListeRdv { let rendezVous: [RdvInscription]? }

/// Jour J des portes ouvertes et rendez-vous d'inscription, miroir de `AccueilVisites.kt`. Aucun cache hors ligne.
struct EcranAccueilVisites: View {
    let modele: AppModele
    @State private var version = 0
    @State private var erreur: String?
    @State private var noms: [String: String] = [:]

    private func agir(_ f: @escaping () async throws -> Void) {
        Task {
            do {
                try await f()
                erreur = nil
                version += 1
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    var body: some View {
        List {
            if let erreur { Text(erreur).foregroundStyle(.red) }
            Chargeur(modele: modele, cle: "po-\(version)", charger: {
                let editions = try await modele.client!.editionsPortesOuvertes()
                guard let e = AccueilVisites.editionCourante(editions, aujourdhui: AccueilVisites.jour(Date())) else {
                    return direct(JourPo(planning: nil))
                }
                return direct(JourPo(planning: try await modele.client!.planningPortesOuvertes(e.id)))
            }) { donnees, _ in
                if let p = donnees.planning {
                    Section("\(p.edition.titre) · \(p.edition.venus) présent(s) sur \(p.edition.inscrits)") {
                        EmptyView()
                    }
                    ForEach(p.creneaux) { c in creneau(c) }
                } else {
                    Section("Portes ouvertes") { Text("Aucune journée portes ouvertes en cours.") }
                }
            }
            Chargeur(modele: modele, cle: "rdv-inscription-\(version)", charger: {
                // Réservé à qui gère les inscriptions : pour les autres, la rubrique n'apparaît pas.
                do {
                    return direct(ListeRdv(rendezVous: try await modele.client!.rendezVousInscription()))
                } catch ErreurApi.interdit {
                    return direct(ListeRdv(rendezVous: nil))
                }
            }) { donnees, _ in
                if let liste = donnees.rendezVous {
                    Section("Rendez-vous d'inscription") {
                        if liste.isEmpty { Text("Aucun rendez-vous à venir.") }
                        ForEach(liste) { r in rendezVous(r) }
                    }
                }
            }
        }
        .navigationTitle("Visites et rendez-vous")
        .masqueSiCapture()
    }

    @ViewBuilder private func creneau(_ c: CreneauPo) -> some View {
        Section(AccueilVisites.titreCreneau(c)) {
            ForEach(c.visiteurs) { v in
                Ligne(titre: "\(v.nom) \(v.prenom)", detail: "\(v.nbPersonnes) pers. \(v.telephone)" + (v.statut == "annule" ? " · annulé" : ""))
                if let action = AccueilVisites.gestePointage(v) {
                    Button(action == "venu" ? "Pointer" : "Retirer le pointage") {
                        agir { try await modele.client!.pointerVisiteur(v.id, action: action) }
                    }
                }
            }
            TextField("Visiteur sans rendez-vous", text: Binding(get: { noms[c.id] ?? "" }, set: { noms[c.id] = $0 }))
            Button("Ajouter") {
                let nom = (noms[c.id] ?? "").trimmingCharacters(in: .whitespaces)
                noms[c.id] = ""
                agir { try await modele.client!.ajouterVisiteur(creneauId: c.id, nom: nom) }
            }
            .disabled((noms[c.id] ?? "").trimmingCharacters(in: .whitespaces).isEmpty)
        }
    }

    @ViewBuilder private func rendezVous(_ r: RdvInscription) -> some View {
        Ligne(titre: "\(r.elevePrenom) \(r.eleveNom) · \(r.niveau)",
              detail: "\(AccueilVisites.moment(r.debut)) · \(r.direction) · \(r.responsableNom) \(r.telephone)")
        if !r.fratrie.isEmpty { Text("Fratrie : \(r.fratrie.joined(separator: ", "))").foregroundStyle(.secondary) }
        if r.statut == "confirme" {
            Button("Est venu") { agir { try await modele.client!.marquerRendezVous(r.id, action: "honore") } }
            Button("N'est pas venu") { agir { try await modele.client!.marquerRendezVous(r.id, action: "non_venu") } }
        }
    }
}
#endif
