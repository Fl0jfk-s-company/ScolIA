#if os(iOS)
import ScolIACore
import SwiftUI

/// « Mon espace RH », ouvert depuis « Mon compte » (socle 49, RH-S1) : mes échéances et mes visites, en lecture seule.
/// Réservé au personnel ; quelqu'un qui n'a pas de dossier RH (le serveur répond « introuvable ») voit un message neutre.
/// Jamais mis en cache hors ligne (échéances datées). L'avis d'une visite n'est jamais affiché : le serveur ne l'envoie pas.
struct EcranMonEspaceRh: View {
    let modele: AppModele
    @State private var echeances: [MonEcheance]?
    @State private var visites: [MaVisite] = []
    @State private var sansDossier = false
    @State private var erreur: String?

    var body: some View {
        List {
            if let e = erreur {
                Section { MessageErreur(texte: e) }
            } else if sansDossier {
                Section { Text(PaieMoi.sansDossier) }
            } else if let echeances {
                Section("Mes échéances") {
                    if echeances.isEmpty { Text(PaieMoi.aucuneEcheance).font(Academie.police(.footnote)) }
                    ForEach(Array(PaieMoi.trierEcheances(echeances).enumerated()), id: \.offset) { _, e in
                        Ligne(titre: PaieMoi.libelleNature(e.nature),
                              detail: "\(PaieMoi.date(e.le)) · \(PaieMoi.phraseDelai(e.joursRestants))",
                              droite: PaieMoi.libelleNiveau(e.niveau))
                    }
                }
                Section("Mes visites") {
                    if visites.isEmpty { Text(PaieMoi.aucuneVisite).font(Academie.police(.footnote)) }
                    ForEach(Array(visites.enumerated()), id: \.offset) { _, v in
                        Ligne(titre: PaieMoi.libelleMotif(v.motif),
                              detail: PaieMoi.detailVisite(v),
                              droite: PaieMoi.libelleEtat(v.etat))
                    }
                    Text(PaieMoi.avisConfidentiel).font(Academie.police(.footnote))
                }
            } else {
                ProgressView().accessibilityLabel("Chargement")
            }
        }
        .navigationTitle("Mon espace RH")
        .task { @MainActor in await charger() }
    }

    @MainActor
    private func charger() async {
        guard let client = modele.client else { return }
        do {
            let e = try await client.paieMesEcheances()
            visites = try await client.paieMesVisites()
            echeances = e
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
            erreur = m
        } catch ErreurApi.introuvable, ErreurApi.interdit {
            sansDossier = true
        } catch {
            if Task.isCancelled || error is CancellationError { return }
            erreur = error.localizedDescription
        }
    }
}
#endif
