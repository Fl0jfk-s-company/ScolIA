#if os(iOS)
import ScolIACore
import SwiftUI

let ecranSpecialites = EcranDeclare(.specialites) { EcranSpecialites(modele: $0.modele) }

/// Découverte des spécialités : l'élève, ou son responsable pour chaque enfant concerné, ajoute ou retire des créneaux puis
/// valide. Le serveur juge tout ; un refus (complet, chevauchement, date passée) est affiché tel quel.
struct EcranSpecialites: View {
    let modele: AppModele
    @State private var version = 0
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        List {
            if let erreur { Text(erreur).foregroundStyle(.red) }
            Chargeur(modele: modele, cle: "specialites-\(version)", charger: {
                Lecture(valeur: try await modele.client!.specialites(), horsLigne: false, horodatage: Date())
            }) { ecran, _ in
                if ecran.campagnes.isEmpty { Text("Aucun choix n'est proposé pour le moment.") }
                ForEach(ecran.campagnes) { c in
                    Section(c.titre) {
                        if !c.description.isEmpty { Text(c.description) }
                        Text("De \(c.minChoix) à \(c.maxChoix) choix." + (c.limite.map { " À faire avant le \(dateFr($0)) inclus." } ?? ""))
                        if !c.ouverte { Text("Les choix sont fermés.") }
                    }
                    ForEach(c.eleves) { e in choix(c, e) }
                }
            }
        }
        .navigationTitle("Spécialités")
    }

    @ViewBuilder
    private func choix(_ c: CampagneSpecialites, _ e: EleveSpecialites) -> some View {
        Section("\(e.nom) (\(e.classe)) : \(e.valide ? "choix validés" : "à valider")") {
            ForEach(c.creneaux.filter { e.choisis.contains($0.id) }) { s in
                Text("Choisi : \(Specialites.libelle(s))")
                if c.ouverte && !e.valide {
                    Button("Retirer \(s.specialite)", role: .destructive) {
                        agir { try await $0.retirerSpecialite(e.eleveId, creneau: s.id) }
                    }
                    .disabled(envoi)
                }
            }
            ForEach(Specialites.proposables(c, e)) { s in
                Button("Ajouter \(Specialites.libelle(s)) (\(Specialites.places(s)))") {
                    agir { try await $0.choisirSpecialite(e.eleveId, creneau: s.id) }
                }
                .disabled(envoi)
            }
            if Specialites.validable(c, e) {
                Button("Valider les choix") { agir { try await $0.validerSpecialites(c.id, eleve: e.eleveId, valider: true) } }
                    .buttonStyle(.borderedProminent)
                    .disabled(envoi)
            }
            if c.ouverte && e.valide {
                Button("Modifier mes choix") { agir { try await $0.validerSpecialites(c.id, eleve: e.eleveId, valider: false) } }
                    .disabled(envoi)
            }
        }
    }

    private func agir(_ action: @escaping (ApiClient) async throws -> Void) {
        Task { @MainActor in
            envoi = true
            erreur = nil
            defer { envoi = false; version += 1 }
            do {
                try await action(modele.client!)
            } catch {
                switch error {
                case ErreurApi.nonAuthentifie: modele.sessionPerdue()
                case ErreurApi.appliTropAncienne(let m): modele.miseAJourRequise = m
                case ErreurApi.horsLigne: erreur = "Pas de réseau : le choix n'est pas parti."
                default: erreur = error.localizedDescription
                }
            }
        }
    }
}
#endif
