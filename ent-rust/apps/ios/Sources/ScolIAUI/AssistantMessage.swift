#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Préparer un message avec l'assistant (socle 30, CH7a serveur), miroir de `AssistantMessage.kt` : on choisit l'élève, on dit ce
/// que le message doit contenir, l'assistant le rédige, puis une carte montre le texte écrit par le serveur. Rien n'est envoyé
/// avant la confirmation, qui demande le déverrouillage de l'appareil (niveau renforcé) puis la session passkey côté serveur.
struct EcranPreparerMessage: View {
    let modele: AppModele
    @State private var saisie = ""
    @State private var terme: String?

    var body: some View {
        List {
            Section {
                TextField("Nom ou prénom de l'élève concerné", text: $saisie).autocorrectionDisabled()
                Button("Chercher") { terme = saisie.trimmingCharacters(in: .whitespaces) }
                    .disabled(saisie.trimmingCharacters(in: .whitespaces).isEmpty || !FicheEleve.termeRecevable(saisie))
            }
            if let q = terme {
                Chargeur(modele: modele, cle: "assistant-eleves#\(q)", charger: { direct(try await modele.client!.listerEleves(q)) }) { liste, _ in
                    if liste.eleves.isEmpty { Text("Aucun élève trouvé.") }
                    ForEach(liste.eleves) { e in
                        NavigationLink { RedactionAssistant(modele: modele, eleve: e) } label: {
                            VStack(alignment: .leading) {
                                Text(FicheEleve.nomComplet(e)).font(.headline)
                                if let c = e.classe { Text(c).font(.subheadline).foregroundStyle(.secondary) }
                            }
                            .accessibilityElement(children: .combine)
                        }
                    }
                }
            }
        }
        .navigationTitle("Préparer un message")
        .masqueSiCapture()
    }
}

private struct RedactionAssistant: View {
    let modele: AppModele
    let eleve: EleveLigne
    @State private var consigne = ""
    @State private var tente = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var carte: BrouillonIa?

    var body: some View {
        if let b = carte {
            CarteBrouillon(modele: modele, depart: b) { carte = nil; consigne = "" }
        } else {
            Form {
                Section("À propos de \(eleve.prenom)") {
                    TextField("Que doit dire le message ?", text: $consigne, axis: .vertical).lineLimit(4...12)
                    BoutonDictee { consigne = Dictee.ajouter(consigne, $0) }
                    Text(AssistantMessage.aideConsigne).font(.footnote).foregroundStyle(.secondary)
                    if tente, let e = AssistantMessage.erreurConsigne(consigne) { Text(e).foregroundStyle(.red) }
                    if let e = erreur { MessageErreur(texte: e) }
                    Button("Rédiger le message") { Task { await rediger() } }.disabled(envoi)
                }
            }
            .navigationTitle("Message pour \(eleve.prenom)")
            .navigationBarTitleDisplayMode(.inline)
            .masqueSiCapture()
        }
    }

    @MainActor
    private func rediger() async {
        tente = true
        guard AssistantMessage.erreurConsigne(consigne) == nil else { return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let m = try await modele.client!.preparerMessage(AssistantMessage.corps(eleveId: eleve.id, consigne: consigne))
            carte = try await modele.client!.brouillonIa(m.brouillonId)
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// La carte à confirmer : aperçu écrit par le serveur, confirmation par déverrouillage de l'appareil, abandon.
private struct CarteBrouillon: View {
    let modele: AppModele
    let depart: BrouillonIa
    let retour: () -> Void
    @State private var b: BrouillonIa?
    @State private var envoi = false
    @State private var erreur: String?
    @State private var resultat: String?

    var body: some View {
        let courant = b ?? depart
        Form {
            if let r = resultat {
                Section { Text(r).font(.headline).accessibilityAddTraits(.updatesFrequently) }
                Section { Button("Retour", action: retour) }
            } else {
                Section { Text(Assistant.mentionParDefaut).font(.footnote).foregroundStyle(.secondary) }
                Section("Message à confirmer") {
                    Text(courant.apercu)
                    Text(AssistantMessage.libelleEtat(courant.etat)).foregroundStyle(.secondary)
                    Text(AssistantMessage.mentionConfirmation).font(.footnote).foregroundStyle(.secondary)
                    if let e = erreur { MessageErreur(texte: e) }
                }
                Section {
                    if AssistantMessage.peutConfirmer(courant) {
                        Button("Confirmer l'envoi") { Task { await confirmer(courant) } }.disabled(envoi)
                    }
                    Button("Abandonner", role: .destructive) { Task { await abandonner(courant) } }.disabled(envoi)
                }
            }
        }
        .navigationTitle("Message à confirmer")
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
    }

    @MainActor
    private func confirmer(_ courant: BrouillonIa) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            if AssistantMessage.exigeDeverrouillage(courant), !(await Verrou.deverrouiller()) {
                erreur = AssistantMessage.deverrouillageRefuse
                return
            }
            let issue = try await modele.client!.confirmerBrouillon(courant.id)
            if issue.issue == "execute" {
                resultat = AssistantMessage.libelleIssue(issue)
            } else {
                b = try await modele.client!.brouillonIa(courant.id)
                erreur = AssistantMessage.libelleIssue(issue)
            }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }

    @MainActor
    private func abandonner(_ courant: BrouillonIa) async {
        envoi = true
        defer { envoi = false }
        do {
            try await modele.client!.abandonnerBrouillon(courant.id)
            resultat = AssistantMessage.abandonne
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
