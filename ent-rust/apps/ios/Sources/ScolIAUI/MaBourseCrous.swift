#if os(iOS)
import ScolIACore
import SwiftUI

/// Section « Ma bourse : assiduité » de l'étudiant (miroir de `MaBourseCrous.kt`) : rien pour qui n'est pas concerné.
struct SectionMaBourse: View {
    let modele: AppModele
    @State private var version = 0
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Chargeur(modele: modele, cle: "ma-bourse#\(version)", charger: {
            do { return Lecture(valeur: try await modele.client!.monDossierBourse(), horsLigne: false, horodatage: Date()) }
            catch ErreurApi.interdit { return Lecture(valeur: MonDossierBourse(), horsLigne: false, horodatage: Date()) }
            catch ErreurApi.introuvable { return Lecture(valeur: MonDossierBourse(), horsLigne: false, horodatage: Date()) }
        }) { d, _ in
            if !d.vide { contenu(d) }
        }
    }

    @ViewBuilder private func contenu(_ d: MonDossierBourse) -> some View {
        Section("Ma bourse : assiduité") {
            if let erreur { Text(erreur).foregroundStyle(.red) }
            ForEach(d.demandes) { demande in
                Ligne(titre: "Justificatif à rendre avant le \(dateFr(demande.echeance))", detail: demande.reponseTexte,
                      droite: BourseCrous.libelleDemande(demande))
                if demande.issue == nil && !demande.repondue {
                    ReponseBourse(libelle: "Votre réponse", envoi: envoi) { texte in
                        ecrire { try await modele.client!.repondreJustificatifBourse(demande.id, texte: texte) }
                    }
                }
            }
            ForEach(d.informations) { i in
                Ligne(titre: "Liste CROUS : \(BourseCrous.libelleNature(i.nature)) du \(dateFr(i.dateFait))",
                      detail: i.observation ?? "Observations attendues jusqu'au \(dateFr(i.repondreAvant))",
                      droite: i.listeSignee ? "Liste signée" : nil)
                if i.observation == nil && !i.listeSignee {
                    ReponseBourse(libelle: "Vos observations", envoi: envoi) { texte in
                        ecrire { try await modele.client!.observerListeCrous(i.id, texte: texte) }
                    }
                }
            }
        }
        if d.majeur && !d.personnes.isEmpty {
            Section("Qui d'autre est prévenu (vous êtes seul destinataire par défaut)") {
                ForEach(d.personnes) { p in
                    HStack {
                        Text(p.nom)
                        Spacer()
                        Button(p.designationId == nil ? "Désigner" : "Retirer") {
                            ecrire {
                                if let designation = p.designationId {
                                    try await modele.client!.retirerDestinataireBourse(designation)
                                } else {
                                    try await modele.client!.designerDestinataireBourse(p.userId)
                                }
                            }
                        }
                        .disabled(envoi)
                    }
                }
            }
        }
    }

    private func ecrire(_ action: @escaping () async throws -> Void) {
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            do {
                try await action()
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de connexion : rien n'a été envoyé."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

private struct ReponseBourse: View {
    let libelle: String
    let envoi: Bool
    let envoyer: (String) -> Void
    @State private var texte = ""

    var body: some View {
        TextField(libelle, text: $texte, axis: .vertical)
        Button("Envoyer (une seule réponse)") {
            envoyer(String(texte.trimmingCharacters(in: .whitespacesAndNewlines).prefix(2000)))
        }
        .disabled(envoi || texte.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
    }
}
#endif
