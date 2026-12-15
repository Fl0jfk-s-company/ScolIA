#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranOrientation = EcranDeclare(.orientation) { EcranOrientation(modele: $0.modele, profil: $0.espace.profil, eleveId: $0.me.eleveId) }

/// Orientation (socle 37) : l'élève, ou la famille pour chacun de ses enfants, suit la rencontre obligatoire et les
/// entretiens d'orientation. Les points abordés ne sont jamais montrés ; les suites seulement si l'équipe les a partagées.
/// Seule écriture : la famille confirme la date proposée ou la décline avec un motif (le serveur juge). Vœux et carnet : web. 403 et 404 sans oracle.
struct EcranOrientation: View {
    let modele: AppModele
    let profil: Profil
    let eleveId: String?

    var body: some View {
        List {
            if profil == .famille {
                AvecEnfants(modele: modele) { SuiviOrientation(modele: modele, profil: profil, eleve: $0.id) }
            } else if let id = eleveId {
                SuiviOrientation(modele: modele, profil: profil, eleve: id)
            } else {
                Text("Aucun suivi d'orientation pour ce compte.")
            }
        }
        .navigationTitle("Orientation")
    }
}

private struct SuiviOrientation: View {
    let modele: AppModele
    let profil: Profil
    let eleve: String
    @State private var version = 0

    var body: some View {
        Section("Rencontre obligatoire") {
            Chargeur(modele: modele, cle: "orientation-rencontres-\(eleve)-\(version)", charger: {
                do { return direct(try await modele.client!.rencontresOrientation(eleve)) }
                catch ErreurApi.interdit { return direct([RencontreOrientation]()) }
                catch ErreurApi.introuvable { return direct([RencontreOrientation]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune rencontre prévue.") }
                ForEach(liste) { r in
                    Ligne(titre: Orientation.libelleRencontre(r.etat),
                          detail: [(r.faiteLe ?? r.prevueLe).map { dateFr($0) }, r.motif].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — "))
                    if Orientation.repondable(r, profil: profil) {
                        ReponseRencontre(modele: modele, rencontre: r) { version += 1 }
                    }
                }
            }
        }
        Section("Entretiens d'orientation") {
            Chargeur(modele: modele, cle: "orientation-entretiens-\(eleve)", charger: {
                do { return direct(try await modele.client!.entretiensOrientation(eleve)) }
                catch ErreurApi.interdit { return direct([EntretienOrientation]()) }
                catch ErreurApi.introuvable { return direct([EntretienOrientation]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucun entretien.") }
                ForEach(liste) { e in
                    Ligne(titre: e.motif,
                          detail: [(e.tenuLe ?? e.prevuLe).map { dateFr($0) }, e.lieu, Orientation.suitesVisibles(e).map { "Suites : \($0)" }]
                              .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — "),
                          droite: Orientation.libelleEntretien(e.etat))
                }
            }
        }
    }
}

/// Confirmer la date proposée, ou la décliner : le refus demande un motif. Clé d'idempotence par rencontre et par réponse.
private struct ReponseRencontre: View {
    let modele: AppModele
    let rencontre: RencontreOrientation
    let apres: () -> Void
    @State private var refus = false
    @State private var motif = ""
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let erreur { Text(erreur).foregroundStyle(.red) }
            HStack {
                Button("Je confirme") { Task { await envoyer(accepte: true) } }
                Button("Cette date ne convient pas") { refus.toggle() }
            }
            .buttonStyle(.bordered)
            .disabled(envoi)
            if refus {
                TextField("Pourquoi (obligatoire)", text: $motif, axis: .vertical)
                Button("Envoyer mon refus") { Task { await envoyer(accepte: false) } }
                    .buttonStyle(.borderedProminent)
                    .disabled(envoi || !Orientation.motifValide(motif))
            }
        }
    }

    @MainActor
    private func envoyer(accepte: Bool) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer("orientation-rencontre:\(rencontre.id):\(accepte ? "oui" : "non")") { (k: String) async throws -> Bool in
                try await modele.client!.repondreRencontreOrientation(rencontre.id, accepte: accepte, motif: accepte ? nil : motif, cle: k)
                return true
            }
            apres()
        } catch {
            switch error {
            case ErreurApi.nonAuthentifie: modele.sessionPerdue()
            case ErreurApi.appliTropAncienne(let m): modele.miseAJourRequise = m
            case ErreurApi.horsLigne: erreur = "Pas de réseau : ta réponse n'est pas partie. Réessaie, elle ne sera pas envoyée deux fois."
            default: erreur = error.localizedDescription
            }
        }
    }
}
#endif
