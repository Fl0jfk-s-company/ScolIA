#if os(iOS)
import ScolIACore
import SwiftUI

let ecranEcrireEtablissement = EcranDeclare(.ecrireEtablissement) { EcranEcrireEtablissement(modele: $0.modele, me: $0.me, espace: $0.espace) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

// Famille et élève : écrire à un service (vie scolaire, secrétariat…), à propos d'un élève, miroir de `EcrireEtablissement.kt`.
// Le serveur recalcule qui peut écrire à quoi et son refus est dit en une phrase ; le texte reste à l'écran tant que l'envoi n'a pas
// abouti. Rien en cache hors ligne.

struct EcranEcrireEtablissement: View {
    let modele: AppModele
    let me: Me
    let espace: Espace

    var body: some View {
        Group {
            switch espace.profil {
            case .eleve:
                if let id = me.eleveId { RedactionEtablissement(modele: modele, eleveId: id, prenom: nil) } else { Text("Compte élève non lié.") }
            default:
                AvecEnfants(modele: modele) { e in RedactionEtablissement(modele: modele, eleveId: e.id, prenom: e.prenom) }
            }
        }
        .navigationTitle("Écrire à l'établissement")
        .masqueSiCapture()
    }
}

private struct RedactionEtablissement: View {
    let modele: AppModele
    let eleveId: String
    let prenom: String?
    @State private var boite: String?
    @State private var sujet = ""
    @State private var message = ""
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var envoye: String?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "boites-\(eleveId)", charger: {
                direct(EcrireEtablissement.trier(try await modele.client!.boitesEcrivables(eleveId)))
            }) { boites, _ in
                if boites.isEmpty {
                    Text(EcrireEtablissement.aucuneBoite)
                } else {
                    let choisie = boites.first { $0.boiteId == boite } ?? (boites.count == 1 ? boites.first : nil)
                    let erreurSaisie = EcrireEtablissement.erreur(sujet: sujet, message: message)
                    Section {
                        if let e = envoye { Text(e).font(Academie.police(.headline)) }
                        Text(prenom.map { "À propos de \($0). Choisissez le service à qui écrire." } ?? "Choisissez le service à qui écrire.")
                    }
                    Section("Service") {
                        ForEach(boites) { b in
                            Button { boite = b.boiteId; envoye = nil } label: {
                                HStack(alignment: .top) {
                                    Image(systemName: choisie?.boiteId == b.boiteId ? "largecircle.fill.circle" : "circle").accessibilityLabel(choisie?.boiteId == b.boiteId ? "choisi" : "non choisi")
                                    VStack(alignment: .leading) {
                                        Text(b.libelle).font(Academie.police(.headline))
                                        let d = EcrireEtablissement.detail(b)
                                        if !d.isEmpty { Text(d).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                                        if let a = b.messageAccueil, !a.isEmpty { Text(a).font(Academie.police(.callout)) }
                                        if choisie?.boiteId == b.boiteId {
                                            ForEach(Array(b.horaires.enumerated()), id: \.offset) { _, h in
                                                Text(EcrireEtablissement.horaire(h)).font(Academie.police(.footnote))
                                            }
                                            if !b.bandeauUrgence.isEmpty { Text(b.bandeauUrgence).font(Academie.police(.footnote)).foregroundStyle(.red) }
                                        }
                                    }
                                }
                            }
                            .foregroundStyle(.primary)
                            .accessibilityAddTraits(choisie?.boiteId == b.boiteId ? .isSelected : [])
                        }
                    }
                    Section("Message") {
                        TextField("Objet", text: $sujet).onChange(of: sujet) { _, v in if v.count > EcrireEtablissement.maxSujet { sujet = String(v.prefix(EcrireEtablissement.maxSujet)) } }
                        TextField("Message", text: $message, axis: .vertical).lineLimit(4...12)
                            .onChange(of: message) { _, v in if v.count > EcrireEtablissement.maxMessage { message = String(v.prefix(EcrireEtablissement.maxMessage)) } }
                        if tente, let e = erreurSaisie { Text(e).foregroundStyle(.red) }
                        if choisie == nil { Text("Choisissez un service pour envoyer.").font(Academie.police(.footnote)) }
                        if let e = erreur { MessageErreur(texte: e) }
                        Button("Envoyer") { tente = true; if erreurSaisie == nil { erreur = nil; confirmer = true } }
                            .disabled(envoi || choisie == nil)
                            .confirmationDialog("Envoyer à \(choisie?.libelle ?? "ce service") ?", isPresented: $confirmer, titleVisibility: .visible) {
                                Button("Envoyer") { if let c = choisie { Task { await envoyer(c) } } }
                            } message: {
                                Text("\(EcrireEtablissement.net(sujet))\n\(String(EcrireEtablissement.net(message).prefix(400)))")
                            }
                    }
                }
            }
        }
    }

    @MainActor
    private func envoyer(_ b: BoiteAccueil) async {
        let corps = EcrireEtablissement.corps(eleveId: eleveId, sujet: sujet, message: message)
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let r = try await modele.cles.executer(EcrireEtablissement.intention(b.boiteId, corps), famille: EcrireEtablissement.famille(b.boiteId, eleveId)) { (k: String) async throws -> OuvertureBoite in
                try await modele.client!.ecrireABoite(b.boiteId, corps, cle: k)
            }
            envoye = EcrireEtablissement.libelleEnvoye(r)
            sujet = ""
            message = ""
            tente = false
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.interdit {
            erreur = EcrireEtablissement.refus
        } catch ErreurApi.horsLigne {
            erreur = EcrireEtablissement.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
