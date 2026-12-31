#if os(iOS)
import ScolIACore
import SwiftUI

let ecranEngagementVoyage = EcranDeclare(.engagementVoyage) { EcranEngagementVoyage(modele: $0.modele, profil: $0.espace.profil) }

// « Autorisation de voyage » (famille, élève majeur), miroir de `EngagementVoyage.kt` (Android) : accepter ou refuser l'engagement d'une
// sortie ou d'un voyage, pour son enfant ou pour soi-même quand on est majeur ; un titulaire peut aussi s'opposer. Le serveur juge tout
// (lien, majorité, prix à jour). Rien en cache hors ligne ; paiements et pièces restent sur le web.

private struct Choix: Identifiable {
    let e: EngagementVoyage
    let decision: String
    var id: String { e.id + decision }
}

struct EcranEngagementVoyage: View {
    let modele: AppModele
    var profil: Profil = .famille
    @State private var choix: Choix?
    @State private var opposition: EngagementVoyage?
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "engagement-voyage", charger: {
                let l: [EngagementVoyage]
                do { l = EngagementVoyageEcran.trier(try await modele.client!.engagementsVoyage()) } catch ErreurApi.interdit { l = [] }
                return Lecture(valeur: l, horsLigne: false, horodatage: Date())
            }) { liste, recharger in
                Section {
                    if let e = erreur { MessageErreur(texte: e) }
                    if let m = message { Text(m) }
                    if liste.isEmpty { Text(EngagementVoyageEcran.aucun) }
                }
                .confirmationDialog(choix?.decision == "refuse" ? "Refuser la participation ?" : "Autoriser la participation ?",
                                    isPresented: Binding(get: { choix != nil }, set: { if !$0 { choix = nil } }), titleVisibility: .visible) {
                    if let c = choix {
                        Button(c.decision == "accepte" ? "Autoriser" : "Refuser", role: c.decision == "accepte" ? nil : .destructive) { Task { await signer(c, recharger) } }
                    }
                } message: {
                    if let c = choix { Text(EngagementVoyageEcran.resumeConfirmation(c.e)) }
                }
                .confirmationDialog("Confirmer votre opposition ?",
                                    isPresented: Binding(get: { opposition != nil }, set: { if !$0 { opposition = nil } }), titleVisibility: .visible) {
                    if let e = opposition {
                        Button("Confirmer mon opposition", role: .destructive) { Task { await opposer(e, recharger) } }
                    }
                } message: {
                    if let e = opposition { Text("\(EngagementVoyageEcran.titre(e)). \(EngagementVoyageEcran.mentionOpposition)") }
                }
                ForEach(liste) { e in
                    Section(EngagementVoyageEcran.titre(e)) {
                        Text(EngagementVoyageEcran.periode(e))
                        if let d = e.destinationLibelle, !d.isEmpty { Text(d).font(Academie.police(.callout)) }
                        if let p = e.pointRendezVous, !p.isEmpty { Text("Rendez-vous : \(p)").font(Academie.police(.callout)) }
                        if let prix = EngagementVoyageEcran.libellePrix(e) { Text(prix).font(Academie.police(.headline)).accessibilityIdentifier("engagement-prix-\(e.participantId)") }
                        if let paiement = EngagementVoyageEcran.libellePaiement(e) { Text(paiement).font(Academie.police(.callout)) }
                        Text(EngagementVoyageEcran.libelleDecision(e.decision)).font(Academie.police(.callout))
                        if e.signable {
                            if e.inscriptionsCloses == true {
                                Text("Inscriptions closes : pour autoriser, adressez-vous au secrétariat.").font(Academie.police(.callout))
                            } else {
                                Button("J'autorise") { choix = Choix(e: e, decision: "accepte") }.disabled(envoi)
                            }
                            Button("Je refuse", role: .destructive) { choix = Choix(e: e, decision: "refuse") }.disabled(envoi)
                        }
                        if EngagementVoyageEcran.peutOpposer(profil, e) {
                            Button("Je m'oppose à cette sortie", role: .destructive) { opposition = e }.disabled(envoi)
                                .accessibilityIdentifier("engagement-opposer-\(e.participantId)")
                        }
                    }
                }
                Section { Text(EngagementVoyageEcran.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
            }
        }
        .navigationTitle("Autorisation de voyage")
        .masqueSiCapture()
    }

    @MainActor
    private func opposer(_ e: EngagementVoyage, _ recharger: () -> Void) async {
        envoi = true
        erreur = nil
        message = nil
        defer { envoi = false; opposition = nil }
        do {
            try await modele.cles.executer(EngagementVoyageEcran.intentionOpposition(e), famille: EngagementVoyageEcran.famille(e)) { (k: String) async throws -> Void in
                try await modele.client!.opposerEngagementVoyage(e, cle: k)
            }
            message = EngagementVoyageEcran.opposition
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
            // Le prix ou la sortie ont pu changer depuis : la carte se relit avant un nouvel essai.
            if case ErreurApi.refus = error { recharger() }
        }
    }

    @MainActor
    private func signer(_ c: Choix, _ recharger: () -> Void) async {
        envoi = true
        erreur = nil
        message = nil
        defer { envoi = false; choix = nil }
        do {
            _ = try await modele.cles.executer(EngagementVoyageEcran.intention(c.e, c.decision), famille: EngagementVoyageEcran.famille(c.e)) { (k: String) async throws -> EtatEngagementVoyage in
                try await modele.client!.signerEngagementVoyage(c.e, decision: c.decision, cle: k)
            }
            message = EngagementVoyageEcran.phrase(c.decision)
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
            // Le prix ou la sortie ont pu changer depuis : la carte se relit avant un nouvel essai.
            if case ErreurApi.refus = error { recharger() }
        }
    }
}
#endif
