#if os(iOS)
import ScolIACore
import SwiftUI

// Livret scolaire du lycée (socle 23, B11). Professeur : rédiger l'appréciation annuelle de ses cours (brouillon ou validée). Élève et
// famille : lire le livret, demander une explication sur l'avis une fois visé. Données d'élèves : lecture à chaque ouverture auprès du
// serveur (jamais le cache hors ligne), aucun rafraîchissement automatique, contenu masqué pendant une recopie d'écran. Le serveur juge
// tout : un refus ou un « introuvable » donne une liste vide ; un livret visé refuse les modifications et le serveur le dit. Écritures
// avec clé d'intention et confirmation avant l'envoi. Tableur, engagements, visa et réponse aux explications : web.

let ecranLslLivret = EcranDeclare(.lslLivret) { EcranLslLivret(modele: $0.modele, espace: $0.espace) }

private func lslDirect<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// 403 et 404 : pas d'oracle d'existence, une liste vide.
private func lslLireOuVide<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

struct EcranLslLivret: View {
    let modele: AppModele
    let espace: Espace

    var body: some View {
        Group {
            switch espace.profil {
            case .personnel: VueLslProfesseur(modele: modele)
            case .eleve, .famille: VueLslFamille(modele: modele)
            }
        }
        .navigationTitle("Livret du lycée")
        .masqueSiCapture()
    }
}

// MARK: - Professeur

private struct VueLslProfesseur: View {
    let modele: AppModele
    @State private var version = 0

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "lsl-mes-cours#\(version)", charger: {
                lslDirect(try await lslLireOuVide([LslLivretCours]()) { try await modele.client!.lslMesCours() })
            }) { cours, _ in
                if cours.isEmpty {
                    Section { Text("Aucun cours à renseigner : le livret ne concerne que les élèves de première et de terminale.") }
                }
                ForEach(cours) { co in
                    Section(co.libelle) {
                        let restantes = LslLivret.restantes(co)
                        Text(restantes == 0 ? "Toutes les appréciations sont validées." : "\(restantes) appréciation(s) à valider.")
                            .font(.footnote).foregroundStyle(.secondary)
                        ForEach(co.eleves) { e in
                            NavigationLink {
                                EcranLslAppreciation(modele: modele, cours: co, eleve: e, apres: { version += 1 })
                            } label: {
                                Ligne(titre: LslLivret.nomComplet(prenom: e.prenom, nom: e.nom), detail: LslLivret.resume(e))
                            }
                            .accessibilityLabel("Appréciation de \(e.prenom) \(e.nom) pour \(co.libelle)")
                        }
                    }
                }
            }
        }
    }
}

/// Rédiger l'appréciation d'un élève : brouillon ou validée. Une confirmation avant chaque envoi.
private struct EcranLslAppreciation: View {
    let modele: AppModele
    let cours: LslLivretCours
    let eleve: LslLivretAppreciation
    let apres: () -> Void
    @State private var texte: String
    @State private var tente = false
    @State private var confirmation: Bool?
    @State private var envoi = false
    @State private var erreur: String?
    @Environment(\.dismiss) private var dismiss

    init(modele: AppModele, cours: LslLivretCours, eleve: LslLivretAppreciation, apres: @escaping () -> Void) {
        self.modele = modele; self.cours = cours; self.eleve = eleve; self.apres = apres
        _texte = State(initialValue: eleve.texte ?? "")
    }

    private var erreurTexte: String? { LslLivret.erreurAppreciation(texte) }
    private var titreConfirmation: String { confirmation == true ? "Valider cette appréciation ?" : "Enregistrer ce brouillon ?" }

    var body: some View {
        List {
            Section(cours.libelle) {
                TextField("Appréciation annuelle", text: $texte, axis: .vertical).lineLimit(4...14)
                Text(tente && erreurTexte != nil ? (erreurTexte ?? "") : "\(texte.trimmingCharacters(in: .whitespacesAndNewlines).count) / \(LslLivret.texteMax) caractères")
                    .font(.footnote).foregroundStyle(tente && erreurTexte != nil ? .red : .secondary)
                Text("État actuel : \(LslLivret.libelleEtat(eleve.etat)).").font(.footnote).foregroundStyle(.secondary)
            }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section {
                Button("Enregistrer le brouillon") { demander(valider: false) }
                    .buttonStyle(.borderless)
                    .disabled(envoi)
                Button("Valider l'appréciation") { demander(valider: true) }
                    .buttonStyle(.borderless)
                    .disabled(envoi)
                    .accessibilityLabel("Valider l'appréciation de \(eleve.prenom) \(eleve.nom)")
            }
        }
        .confirmationDialog(titreConfirmation,
                            isPresented: Binding(get: { confirmation != nil }, set: { if !$0 { confirmation = nil } }),
                            titleVisibility: .visible, presenting: confirmation) { valider in
            Button(valider ? "Valider" : "Enregistrer") { enregistrer(valider: valider) }
        } message: { valider in
            Text(valider
                 ? "Elle est enregistrée comme validée, et reste modifiable tant que le chef d'établissement n'a pas visé le livret de l'élève."
                 : "Le brouillon est enregistré ; il compte comme « à valider » dans le livret.")
        }
        .navigationTitle(LslLivret.nomComplet(prenom: eleve.prenom, nom: eleve.nom))
        .masqueSiCapture()
    }

    private func demander(valider: Bool) {
        tente = true
        if erreurTexte == nil { confirmation = valider }
    }

    private func enregistrer(valider: Bool) {
        let corps = LslLivret.corpsAppreciation(coursId: cours.coursId, eleve: eleve, texte: texte, valider: valider)
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            let echec = await executerInclusion(modele, coupure: LslLivret.messageCoupure) {
                try await modele.cles.executer(LslLivret.intentionAppreciation(corps)) { (k: String) async throws -> Void in
                    try await modele.client!.lslEnregistrerAppreciation(corps, cle: k)
                }
            }
            erreur = echec
            if echec == nil {
                apres()
                dismiss()
            }
        }
    }
}

// MARK: - Élève et famille

private struct VueLslFamille: View {
    let modele: AppModele
    @State private var version = 0
    @State private var confirmation: String?

    var body: some View {
        List {
            if let c = confirmation { Section { Text(c).font(.headline) } }
            Chargeur(modele: modele, cle: "lsl-moi#\(version)", charger: {
                lslDirect(try await lslLireOuVide([LslLivretMoi]()) { try await modele.client!.lslMoi() })
            }) { livrets, _ in
                if livrets.isEmpty { Section { Text(LslLivret.aucunLivret) } }
                ForEach(livrets) { m in
                    Section(LslLivret.nomComplet(prenom: m.prenom, nom: m.nom)) {
                        if let avis = m.avis {
                            Ligne(titre: "Avis pour l'examen", detail: LslLivret.libelleAvis(avis), droite: m.viseLe.map { "Visé le \(dateFr($0))" })
                        } else {
                            Text("L'avis pour l'examen n'est pas encore communiqué : il le sera une fois visé par le chef d'établissement.")
                        }
                    }
                    Section("Engagements et responsabilités") {
                        if m.engagements.isEmpty { Text("Aucun engagement renseigné.") }
                        ForEach(Array(m.engagements.enumerated()), id: \.offset) { item in Text(item.element) }
                    }
                    if m.avis != nil {
                        Section("Mes demandes d'explication") {
                            if m.demandes.isEmpty { Text("Aucune demande.") }
                            ForEach(m.demandes) { d in
                                VStack(alignment: .leading, spacing: 4) {
                                    Ligne(titre: d.message, detail: "Demandée le \(dateFr(d.demandeeLe))", droite: LslLivret.libelleDemande(d))
                                    if let r = d.reponse { Text(r).font(.callout) }
                                }
                            }
                            if LslLivret.peutDemander(m) {
                                NavigationLink("Demander une explication") {
                                    EcranLslDemande(modele: modele, livret: m, apres: {
                                        confirmation = LslLivret.demandeEnvoyee
                                        version += 1
                                    })
                                }
                                .accessibilityLabel("Demander une explication sur l'avis de \(m.prenom) \(m.nom)")
                            }
                        }
                    }
                }
            }
        }
    }
}

private struct EcranLslDemande: View {
    let modele: AppModele
    let livret: LslLivretMoi
    let apres: () -> Void
    @State private var texte = ""
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @Environment(\.dismiss) private var dismiss

    private var erreurTexte: String? { LslLivret.erreurMessage(texte) }

    var body: some View {
        List {
            Section("Votre question") {
                TextField("Votre question sur l'avis", text: $texte, axis: .vertical).lineLimit(3...10)
                Text(tente && erreurTexte != nil ? (erreurTexte ?? "") : "Votre question est transmise à l'établissement, qui vous répondra ici. Une seule demande à la fois.")
                    .font(.footnote).foregroundStyle(tente && erreurTexte != nil ? .red : .secondary)
            }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section {
                Button("Envoyer la demande") {
                    tente = true
                    if erreurTexte == nil { confirmer = true }
                }
                .buttonStyle(.borderless)
                .disabled(envoi)
            }
        }
        .confirmationDialog("Envoyer cette demande ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") { envoyer() }
        } message: {
            Text("Elle concerne l'avis pour l'examen de \(LslLivret.nomComplet(prenom: livret.prenom, nom: livret.nom)).")
        }
        .navigationTitle("Demander une explication")
        .masqueSiCapture()
    }

    private func envoyer() {
        let corps = LslLivret.corpsMessage(texte)
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            let echec = await executerInclusion(modele, coupure: LslLivret.messageCoupure) {
                try await modele.cles.executer(LslLivret.intentionDemande(livret.eleveId, corps)) { (k: String) async throws -> Void in
                    try await modele.client!.lslDemanderExplication(livret.eleveId, corps, cle: k)
                }
            }
            erreur = echec
            if echec == nil {
                apres()
                dismiss()
            }
        }
    }
}
#endif
