#if os(iOS)
import ScolIACore
import SwiftUI

let ecranPropositionsDossier = EcranDeclare(.propositionsDossier) { EcranPropositionsDossier(modele: $0.modele, me: $0.me, espace: $0.espace) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

// Famille (ou élève majeur) : proposer la correction d'une information du dossier, miroir de `PropositionsDossier.kt` (Android).
// Une proposition, jamais une modification directe : le secrétariat décide. Seuls les champs sans pièce se proposent ici (la pièce se
// dépose sur le web). Le texte reste à l'écran après un échec ; rien en cache hors ligne.

struct EcranPropositionsDossier: View {
    let modele: AppModele
    let me: Me
    let espace: Espace

    var body: some View {
        Group {
            switch espace.profil {
            case .eleve:
                if let id = me.eleveId { Proposer(modele: modele, eleveId: id) } else { Text("Compte élève non lié.") }
            default:
                AvecEnfants(modele: modele) { e in Proposer(modele: modele, eleveId: e.id) }
            }
        }
        .navigationTitle("Corriger le dossier")
        .masqueSiCapture()
    }
}

private struct ChampsEtDemandes {
    let champs: [ChampSignalable]
    let libelles: [String: String]
    let demandes: [PropositionDossier]
}

private struct Proposer: View {
    let modele: AppModele
    let eleveId: String
    @State private var champ: String?
    @State private var saisie = ""
    @State private var commentaire = ""
    @State private var erreurSaisie: String?
    @State private var confirmer = false
    @State private var aRetirer: PropositionDossier?
    @State private var envoi = false
    @State private var erreur: String?
    @State private var message: String?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "propositions-\(eleveId)", charger: {
                var champs: [ChampSignalable] = []
                var demandes: [PropositionDossier] = []
                do { champs = try await modele.client!.champsSignalables(eleveId) } catch ErreurApi.interdit {}
                do { demandes = PropositionsDossier.trier(try await modele.client!.mesPropositionsDossier(eleveId)) } catch ErreurApi.interdit {}
                // Les champs qui exigent une pièce ne se proposent pas ici, mais une demande faite sur le web garde leur libellé.
                let libelles = Dictionary(champs.map { ($0.code, $0.libelle) }, uniquingKeysWith: { a, _ in a })
                return direct(ChampsEtDemandes(champs: PropositionsDossier.demandables(champs), libelles: libelles, demandes: demandes))
            }) { lu, recharger in
                let libelles = lu.libelles
                let choisi = lu.champs.first { $0.code == champ }
                if let m = message { Section { Text(m).font(Academie.police(.headline)) } }
                // Sans champ choisi, le cadre de saisie n'est pas affiché : l'échec d'un retrait se dit ici.
                if choisi == nil, let e = erreur { Section { MessageErreur(texte: e) } }
                Section("Mes demandes") {
                    if lu.demandes.isEmpty { Text(PropositionsDossier.aucuneDemande) }
                    ForEach(lu.demandes) { p in
                        VStack(alignment: .leading, spacing: 2) {
                            Text(PropositionsDossier.titre(p, libelles)).font(Academie.police(.headline))
                            Text(PropositionsDossier.detail(p)).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                            if let t = PropositionsDossier.precision(p) { Text(t).font(Academie.police(.footnote)) }
                            if PropositionsDossier.retirable(p) {
                                Button("Retirer ma demande", role: .destructive) { erreur = nil; aRetirer = p }.buttonStyle(.borderless).disabled(envoi)
                            }
                        }
                    }
                }
                .confirmationDialog("Retirer cette demande ?", isPresented: Binding(get: { aRetirer != nil }, set: { if !$0 { aRetirer = nil } }), titleVisibility: .visible) {
                    if let p = aRetirer {
                        Button("Retirer", role: .destructive) { Task { await retirer(p, recharger) } }
                    }
                }
                Section("Proposer une correction") {
                    if lu.champs.isEmpty {
                        Text(PropositionsDossier.aucunChamp)
                    } else {
                        ForEach(lu.champs) { ch in
                            Button { champ = ch.code; saisie = ""; erreurSaisie = nil; message = nil } label: {
                                HStack {
                                    Image(systemName: choisi?.code == ch.code ? "largecircle.fill.circle" : "circle").accessibilityLabel(choisi?.code == ch.code ? "choisi" : "non choisi")
                                    Text(ch.libelle)
                                }
                            }
                            .foregroundStyle(.primary)
                            .accessibilityAddTraits(choisi?.code == ch.code ? .isSelected : [])
                        }
                    }
                }
                if let ch = choisi {
                    Section {
                        if PropositionsDossier.forme(ch.code) == .sexe {
                            Picker("Sexe", selection: $saisie) {
                                Text("—").tag("")
                                Text("Masculin").tag("M")
                                Text("Féminin").tag("F")
                            }
                            .pickerStyle(.segmented)
                        } else {
                            TextField("Nouvelle valeur", text: $saisie)
                                .onChange(of: saisie) { _, v in
                                    erreurSaisie = nil
                                    if v.count > PropositionsDossier.valeurMax { saisie = String(v.prefix(PropositionsDossier.valeurMax)) }
                                }
                        }
                        if let a = PropositionsDossier.aide(ch.code) { Text(a).font(Academie.police(.footnote)) }
                        TextField("Précision (facultatif)", text: $commentaire, axis: .vertical).lineLimit(2...5)
                            .onChange(of: commentaire) { _, v in if v.count > PropositionsDossier.commentaireMax { commentaire = String(v.prefix(PropositionsDossier.commentaireMax)) } }
                        if let e = erreurSaisie { Text(e).foregroundStyle(.red) }
                        Text(PropositionsDossier.mention).font(Academie.police(.footnote))
                        if let e = erreur { MessageErreur(texte: e) }
                        Button("Envoyer la demande") {
                            let r = PropositionsDossier.valeur(ch.code, saisie)
                            erreurSaisie = r.erreur
                            if r.valeur != nil { erreur = nil; confirmer = true }
                        }
                        .disabled(envoi)
                        .confirmationDialog("Envoyer cette demande ?", isPresented: $confirmer, titleVisibility: .visible) {
                            Button("Envoyer") { Task { await proposer(ch, recharger) } }
                        } message: {
                            Text("\(ch.libelle) : \(saisie.trimmingCharacters(in: .whitespacesAndNewlines))\nLe secrétariat vérifiera avant de modifier le dossier.")
                        }
                    }
                }
            }
        }
    }

    @MainActor
    private func proposer(_ ch: ChampSignalable, _ recharger: () -> Void) async {
        guard let v = PropositionsDossier.valeur(ch.code, saisie).valeur else { return }
        let corps = PropositionsDossier.corps(ch.code, v, commentaire)
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let r = try await modele.cles.executer(PropositionsDossier.intention(eleveId, corps), famille: PropositionsDossier.famille(eleveId)) { (k: String) async throws -> ResultatDepotProposition in
                try await modele.client!.proposerCorrection(eleveId, corps, cle: k)
            }
            message = PropositionsDossier.messageDepot(r)
            saisie = ""
            commentaire = ""
            champ = nil
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.interdit {
            erreur = PropositionsDossier.refus
        } catch {
            erreur = error.localizedDescription
        }
    }

    @MainActor
    private func retirer(_ p: PropositionDossier, _ recharger: () -> Void) async {
        envoi = true
        erreur = nil
        defer { envoi = false; aRetirer = nil }
        do {
            try await modele.cles.executer(PropositionsDossier.intentionRetrait(p.id)) { (k: String) async throws -> Void in
                try await modele.client!.retirerProposition(p.id, cle: k)
            }
            message = PropositionsDossier.retrait
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.interdit {
            erreur = PropositionsDossier.refus
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
