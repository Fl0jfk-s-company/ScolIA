#if os(iOS)
import ScolIACore
import SwiftUI

let ecranDemandesFamille = EcranDeclare(.changements) { EcranDemandesFamille(modele: $0.modele) }

/// Famille : signaler un changement au secrétariat (socle 4, A7) et suivre ses demandes, miroir de `DemandesFamille.kt`.
/// Lecture directe, rien sur l'appareil ; envoi et retrait confirmés.
struct EcranDemandesFamille: View {
    let modele: AppModele

    var body: some View {
        AvecEnfants(modele: modele) { enfant in Changements(modele: modele, enfant: enfant) }
            .navigationTitle("Signaler un changement")
            .masqueSiCapture()
    }
}

private struct Changements: View {
    let modele: AppModele
    let enfant: EnfantFamille
    @State private var cible = "adresse"
    @State private var saisie = SaisieChangement()
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var info: String?
    @State private var erreur: String?
    @State private var version = 0
    @State private var aRetirer: DemandeFamille?

    var body: some View {
        Form {
            Section {
                Text(DemandesFamille.mentionVerification).font(Academie.police(.subheadline))
                if let i = info { Text(i) }
                if let e = erreur { MessageErreur(texte: e) }
            }
            Section("Que voulez-vous signaler pour \(enfant.prenom) ?") {
                Picker("Nature", selection: $cible) {
                    ForEach(DemandesFamille.cibles(peutAutoriserSorties: enfant.peutAutoriserSorties ?? false), id: \.self) {
                        Text(DemandesFamille.libelleCible($0)).tag($0)
                    }
                }
                .pickerStyle(.inline)
                .labelsHidden()
            }
            Section {
                champs
                if tente, let m = DemandesFamille.erreur(cible, saisie) { Text(m).foregroundStyle(.red) }
                Button("Envoyer la demande") {
                    tente = true
                    if DemandesFamille.erreur(cible, saisie) == nil { confirmer = true }
                }
                .disabled(envoi)
                .accessibilityIdentifier("changement-envoyer")
            }
            Section("Mes demandes") {
                Chargeur(modele: modele, cle: "changements-\(version)", charger: {
                    Lecture(valeur: try await modele.client!.mesDemandesFamille(), horsLigne: false, horodatage: Date())
                }) { demandes, _ in
                    if demandes.isEmpty { Text("Aucune demande.") }
                    ForEach(demandes) { d in
                        Ligne(titre: "\(DemandesFamille.libelleCible(d.cible)) : \(d.eleveNom)",
                              detail: [dateFr(d.creeLe), DemandesFamille.libelleStatut(d.statut), d.decisionMotif, DemandesFamille.resume(d.champs)]
                                .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · "))
                        if DemandesFamille.retirable(d) {
                            Button("Retirer", role: .destructive) { aRetirer = d }.disabled(envoi)
                        }
                    }
                }
            }
        }
        .confirmationDialog("Envoyer la demande ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") { envoyer() }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("\(DemandesFamille.libelleCible(cible)) pour \(enfant.prenom). \(DemandesFamille.mentionVerification)")
        }
        .confirmationDialog("Retirer cette demande ?", isPresented: Binding(get: { aRetirer != nil }, set: { if !$0 { aRetirer = nil } }),
                            titleVisibility: .visible, presenting: aRetirer) { d in
            Button("Retirer", role: .destructive) {
                agir("Demande retirée.") {
                    try await modele.cles.executer("retrait-changement:\(d.id)") { (k: String) in try await modele.client!.retirerDemandeFamille(d.id, cle: k) }
                }
            }
        }
    }

    @ViewBuilder
    private var champs: some View {
        switch cible {
        case "adresse":
            TextField("Ma nouvelle adresse", text: $saisie.adresse, axis: .vertical).lineLimit(3...)
            Text("Elle ne concerne que vous ; l'autre responsable ne la voit pas.").font(Academie.police(.footnote))
        case "contact_urgence", "remise":
            TextField("Prénom", text: $saisie.prenom)
            TextField("Nom", text: $saisie.nom)
            TextField("Téléphone", text: $saisie.telephone).keyboardType(.phonePad)
            TextField("Lien avec l'enfant (grand-mère, voisin…)", text: $saisie.relation)
        case "responsable", "situation":
            TextField("Qu'est-ce qui change ?", text: $saisie.texte, axis: .vertical).lineLimit(3...)
            Text(DemandesFamille.mentionSante).font(Academie.police(.footnote))
        default:
            TextField("Assureur", text: $saisie.assureur)
            TextField("Numéro de contrat (facultatif)", text: $saisie.contrat)
            TextField("Valable du (jj/mm/aaaa)", text: $saisie.du)
            TextField("au (jj/mm/aaaa)", text: $saisie.au)
            Toggle("Responsabilité civile", isOn: $saisie.civile)
            Toggle("Individuelle accident", isOn: $saisie.accident)
        }
    }

    private func envoyer() {
        guard let corps = DemandesFamille.corps(eleveId: enfant.id, cible: cible, saisie) else { return }
        agir("Demande envoyée au secrétariat.") {
            try await modele.cles.executer(DemandesFamille.intention(corps)) { (k: String) in try await modele.client!.deposerDemandeFamille(corps, cle: k) }
            saisie = SaisieChangement()
            tente = false
        }
    }

    private func agir(_ message: String, _ action: @escaping @MainActor () async throws -> Void) {
        Task { @MainActor in
            envoi = true
            info = nil
            erreur = nil
            defer { envoi = false }
            do {
                try await action()
                info = message
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : la demande n'est peut-être pas partie. Vérifiez « Mes demandes » avant de la renvoyer."
                version += 1
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
