#if os(iOS)
import ScolIACore
import SwiftUI

/// Examens (socle 38), miroir de `Examens.kt`, en lecture seule : convocations, résultats publiés (EX13), certifications,
/// cérémonie de remise. L'élève ne voit que ses convocations et ses résultats. L'accord de publication, l'opposition au
/// droit à l'image et la réponse à l'invitation se font sur le web. Rien en cache hors ligne (résultats, aménagements).
struct EcranExamens: View {
    let modele: AppModele
    let profil: Profil
    let eleveId: String?

    var body: some View {
        Group {
            if profil == .eleve {
                if let eleveId {
                    SectionsExamens(modele: modele, eleveId: eleveId, prenom: "vous", famille: false)
                } else {
                    List { Text("Votre compte n'est pas rattaché à un élève.") }
                }
            } else {
                AvecEnfants(modele: modele) { enfant in
                    SectionsExamens(modele: modele, eleveId: enfant.id, prenom: enfant.prenom, famille: true)
                }
            }
        }
        .navigationTitle("Examens")
        .masqueSiCapture()
    }
}

private struct SectionsExamens: View {
    let modele: AppModele
    let eleveId: String
    let prenom: String
    let famille: Bool

    var body: some View {
        List {
            Section("Calendrier des épreuves") {
                Chargeur(modele: modele, cle: "calendrier-examens", charger: {
                    Lecture(valeur: try await modele.client!.mesEpreuvesExamens(), horsLigne: false, horodatage: Date())
                }) { toutes, _ in
                    let l = Examens.calendrierDe(eleveId, toutes)
                    if l.isEmpty { Text("Aucun calendrier publié pour \(prenom).") }
                    ForEach(Array(l.enumerated()), id: \.offset) { _, e in
                        Ligne(titre: e.libelle, detail: Examens.detailEpreuve(e))
                    }
                }
            }
            Section("Convocations") {
                Chargeur(modele: modele, cle: "convocations-examens", charger: {
                    Lecture(valeur: try await modele.client!.mesConvocationsExamens(), horsLigne: false, horodatage: Date())
                }) { toutes, _ in
                    let l = Examens.convocationsDe(eleveId, toutes)
                    if l.isEmpty { Text("Aucune convocation pour \(prenom).") }
                    ForEach(Array(l.enumerated()), id: \.offset) { _, c in
                        VStack(alignment: .leading) {
                            Ligne(titre: c.libelle, detail: Examens.detailConvocation(c))
                            ForEach(Examens.complementsConvocation(c), id: \.self) { Text($0).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                        }
                    }
                }
            }
            Section("Inscriptions") {
                Chargeur(modele: modele, cle: "inscriptions-examens", charger: {
                    Lecture(valeur: try await modele.client!.mesInscriptionsExamens(), horsLigne: false, horodatage: Date())
                }) { toutes, _ in
                    let l = Examens.inscriptionsDe(eleveId, toutes)
                    if l.isEmpty { Text("Aucune inscription pour \(prenom).") }
                    ForEach(l) { i in
                        Ligne(titre: Examens.libelleExamen(i.examen), detail: Examens.etatInscription(i))
                    }
                }
            }
            Section("Résultats") {
                Chargeur(modele: modele, cle: "resultats-examens", charger: {
                    Lecture(valeur: try await modele.client!.mesResultatsExamens(), horsLigne: false, horodatage: Date())
                }) { tous, _ in
                    let l = Examens.resultatsDe(eleveId, tous)
                    if l.isEmpty { Text("Aucun résultat publié pour \(prenom).") }
                    ForEach(l) { r in
                        Ligne(titre: Examens.titreResultat(r), detail: Examens.detailResultat(r), droite: Examens.libelleDecision(r.decision))
                    }
                }
            }
            if famille {
                Section("Oraux") {
                    Chargeur(modele: modele, cle: "oraux-examens", charger: {
                        Lecture(valeur: Examens.ordonnerPassagesOraux(try await modele.client!.mesPassagesOraux()), horsLigne: false, horodatage: Date())
                    }) { passages, _ in
                        if passages.isEmpty { Text("Aucun passage d'oral prévu.") }
                        ForEach(Array(passages.enumerated()), id: \.offset) { _, p in
                            Ligne(titre: "Passage d'oral", detail: Examens.detailPassageOral(p), droite: Examens.libelleEtatPassageOral(p.etat))
                        }
                        if !passages.isEmpty { Text(Examens.mentionOraux).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                    }
                }
                Section("Certifications") {
                    Chargeur(modele: modele, cle: "certifications-\(eleveId)", charger: {
                        Lecture(valeur: Examens.ordonnerPassages(try await modele.client!.certificationsEleve(eleveId)), horsLigne: false, horodatage: Date())
                    }) { passages, _ in
                        if passages.isEmpty { Text("Aucun passage de certification pour \(prenom).") }
                        ForEach(passages) { p in
                            Ligne(titre: p.certification, detail: Examens.detailPassage(p), droite: Examens.libelleResultat(p.resultat))
                        }
                    }
                }
                Section("Cérémonie de remise") {
                    Chargeur(modele: modele, cle: "invitations-\(eleveId)", charger: {
                        Lecture(valeur: Examens.ordonnerInvitations(try await modele.client!.invitationsEleve(eleveId)), horsLigne: false, horodatage: Date())
                    }) { invitations, _ in
                        if invitations.isEmpty { Text("Aucune cérémonie ouverte pour \(prenom).") }
                        ForEach(invitations) { i in
                            VStack(alignment: .leading) {
                                Ligne(titre: i.titre, detail: Examens.detailInvitation(i))
                                ForEach(Examens.decisionsInvitation(i), id: \.self) { Text($0).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                            }
                        }
                    }
                }
                Section { Text(Examens.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
            }
        }
    }
}

/// Écran du module (registre).
let ecranExamens = EcranDeclare(.examens) { EcranExamens(modele: $0.modele, profil: $0.espace.profil, eleveId: $0.me.eleveId) }
#endif
