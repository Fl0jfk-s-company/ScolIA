#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Mon BTS (socle 51, PBA3-b), lecture seule : modes d'évaluation, dates de CCF à venir (jamais une note), bénéfices, crédits décidés,
/// attestations et stages. Aucune décision ici : tout ce qui écrit reste sur le web (D-003). 403 et 404 sans oracle.
struct EcranPostbacBts: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "postbac-bts-moi", charger: {
                do { return direct(try await modele.client!.monBts()) }
                catch ErreurApi.interdit { return direct(MonBts(eleveId: "")) }
                catch ErreurApi.introuvable { return direct(MonBts(eleveId: "")) }
            }) { v, _ in
                if v.candidatures.isEmpty { Text("Aucun BTS à afficher.") }
                ForEach(v.candidatures) { c in UneCandidatureBts(candidature: c) }
                if !v.benefices.isEmpty {
                    Section("Bénéfices d'épreuve") {
                        ForEach(Array(v.benefices.enumerated()), id: \.offset) { _, b in
                            Ligne(titre: PostbacBts.libelleBenefice(b))
                        }
                    }
                }
                if !v.attestations.isEmpty {
                    Section("Attestations de crédits") {
                        ForEach(v.attestations) { a in
                            Ligne(titre: "Délivrée le \(dateFr(a.delivreeLe))",
                                  detail: PostbacBts.libelleAttestation(a, dateFr: dateFr(a.conseilConsulteLe)))
                        }
                        Text("Le PDF de l'attestation se télécharge sur le web.").font(.footnote)
                    }
                }
                if !v.stages.isEmpty {
                    Section("Stages") {
                        ForEach(Array(v.stages.enumerated()), id: \.offset) { _, s in
                            Ligne(titre: s.libelle, detail: "du \(dateFr(s.du)) au \(dateFr(s.au))")
                        }
                    }
                }
            }
        }
        .navigationTitle("Mon BTS")
    }
}

private struct UneCandidatureBts: View {
    let candidature: CandidatureBts

    var body: some View {
        Section(candidature.libelle) {
            Ligne(titre: "Session \(candidature.session)", detail: candidature.voie, droite: candidature.specialiteCode)
        }
        if !candidature.modes.isEmpty {
            Section("Mode d'évaluation par épreuve") {
                ForEach(Array(candidature.modes.enumerated()), id: \.offset) { _, m in
                    Ligne(titre: "Épreuve \(m.epreuveCode)", detail: m.motif, droite: PostbacBts.libelleMode(m.mode))
                }
            }
        }
        if !candidature.ccfAVenir.isEmpty {
            Section("Prochains CCF (dates seulement)") {
                ForEach(Array(candidature.ccfAVenir.enumerated()), id: \.offset) { _, f in
                    Ligne(titre: f.libelle, droite: dateFr(f.prevueLe))
                }
            }
        }
        Section("Crédits : \(PostbacBts.totalCredits(candidature))") {
            ForEach(Array(candidature.credits.enumerated()), id: \.offset) { _, k in
                Ligne(titre: "\(k.libelle) (\(k.uniteCode))", detail: PostbacBts.etatCredit(k), droite: PostbacBts.credits(k.credits))
            }
        }
    }
}
#endif
