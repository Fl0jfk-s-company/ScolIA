#if os(iOS)
import ScolIACore
import SwiftUI
import UniformTypeIdentifiers

/// Recherche par nom dans ce que je peux ouvrir.
struct RechercheEspaces: View {
    let modele: AppModele
    let ouvrir: (ResultatEspace) -> Void
    @State private var saisie = ""
    @State private var trouves: [ResultatEspace]?
    @State private var erreur: String?

    var body: some View {
        Section {
            TextField("Chercher un document ou un dossier", text: $saisie)
                .onSubmit(chercher)
            Button("Chercher", action: chercher)
            if let e = erreur { MessageErreur(texte: e) }
            if let l = trouves {
                if l.isEmpty { Text("Rien de ce nom dans ce que vous pouvez ouvrir.") }
                ForEach(l) { r in
                    Button { ouvrir(r) } label: {
                        VStack(alignment: .leading) {
                            Text(r.dossier ? r.nom + "/" : r.nom)
                            Text(r.espaceLibelle).font(.subheadline).foregroundStyle(.secondary)
                        }
                    }
                }
            }
        }
    }

    private func chercher() {
        let q = saisie.trimmingCharacters(in: .whitespaces)
        guard q.count >= 2 else { return }
        Task {
            do { trouves = try await modele.client!.rechercherEspaces(q); erreur = nil }
            catch ErreurApi.nonAuthentifie { modele.sessionPerdue() }
            catch { erreur = error.localizedDescription }
        }
    }
}

/// Commentaires d'un document : lire, répondre, retirer le sien, signaler.
struct VueCommentaires: View {
    let modele: AppModele
    let elementId: String
    let nom: String
    @State private var version = 0
    @State private var texte = ""
    @State private var reponseA: CommentaireEspace?
    @State private var aSignaler: (String, String)?
    @State private var message: String?
    @State private var erreur: String?
    @Environment(\.dismiss) private var fermer

    var body: some View {
        NavigationStack {
            List {
                if let m = message { Text(m) }
                if let e = erreur { MessageErreur(texte: e) }
                Chargeur(modele: modele, cle: "commentaires-\(elementId)#\(version)", charger: {
                    Lecture(valeur: try await modele.client!.commentairesEspace(elementId), horsLigne: false, horodatage: Date())
                }) { (fil: FilCommentaires, _) in
                    if fil.commentaires.isEmpty { Text("Aucun commentaire.") }
                    ForEach(Echanges.ordonner(fil.commentaires)) { c in
                        VStack(alignment: .leading, spacing: 4) {
                            Text(c.auteurNom).font(.headline)
                            Text(Echanges.texte(c))
                            HStack {
                                if fil.peutCommenter { Button("Répondre") { reponseA = c } }
                                if c.aMoi && c.etat == "visible" {
                                    Button("Retirer") { agir("Commentaire retiré. Les animateurs peuvent encore le lire.") { try await modele.client!.retirerCommentaireEspace(c.id) } }
                                }
                                if !c.aMoi && c.etat == "visible" { Button("Signaler") { aSignaler = ("commentaire", c.id) } }
                            }
                            .buttonStyle(.borderless)
                        }
                        .padding(.leading, c.parentId == nil ? 0 : 24)
                    }
                    if fil.peutCommenter {
                        if let r = reponseA { Button("En réponse à \(r.auteurNom) (annuler)") { reponseA = nil } }
                        TextField("Votre commentaire, visible avec votre nom", text: $texte, axis: .vertical)
                        Button("Publier") {
                            let t = String(texte.trimmingCharacters(in: .whitespacesAndNewlines).prefix(1000))
                            let parent = reponseA?.id
                            guard !t.isEmpty else { return }
                            agir("Commentaire publié.") {
                                try await modele.client!.commenterEspace(elementId, texte: t, parent: parent)
                                texte = ""
                                reponseA = nil
                            }
                        }
                    } else if !fil.ouverts {
                        Text("Les commentaires sont fermés dans cet espace.")
                    }
                }
                Button("Signaler ce document") { aSignaler = ("element", elementId) }
                if let vise = aSignaler {
                    Section("Motif du signalement. Le 3018 et le 119 sont gratuits.") {
                        ForEach(Echanges.motifs, id: \.0) { m in
                            Button(m.1) {
                                aSignaler = nil
                                agir("Signalement envoyé.") { try await modele.client!.signalerEspace(vise.0, id: vise.1, motif: m.0) }
                            }
                        }
                        Button("Annuler") { aSignaler = nil }
                    }
                }
            }
            .navigationTitle(nom)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Fermer") { fermer() } } }
        }
    }

    private func agir(_ dit: String, _ action: @escaping () async throws -> Void) {
        Task {
            do { try await action(); message = dit; erreur = nil; version += 1 }
            catch ErreurApi.nonAuthentifie { modele.sessionPerdue() }
            catch { erreur = error.localizedDescription }
        }
    }
}

/// Ce que l'écran du casier montre pour une personne (moi, ou un enfant).
private struct DossierCasier: Identifiable {
    let enfant: String?
    let prenom: String
    let remises: [RemiseRecue]
    let portfolio: Portfolio?
    var id: String { enfant ?? "moi" }
}

private struct FichierRecu: FileDocument {
    static var readableContentTypes: [UTType] { [.data] }
    let donnees: Data
    init(donnees: Data) { self.donnees = donnees }
    init(configuration: ReadConfiguration) throws { donnees = configuration.file.regularFileContents ?? Data() }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper { FileWrapper(regularFileWithContents: donnees) }
}

/// Casier (ce qu'on m'a remis) et portfolio, pour l'élève ; ce qui est montré, pour la famille.
struct EcranCasier: View {
    let modele: AppModele
    let profil: Profil
    @State private var version = 0
    @State private var message: String?
    @State private var erreur: String?
    @State private var exporte: FichierRecu?
    @State private var nomExporte = ""
    @State private var enregistrement = false
    @State private var verser = false

    var body: some View {
        List {
            if let m = message { Text(m) }
            if let e = erreur { MessageErreur(texte: e) }
            Chargeur(modele: modele, cle: "casier#\(version)", charger: {
                Lecture(valeur: try await charger(), horsLigne: false, horodatage: Date())
            }) { (dossiers: [DossierCasier], _) in
                ForEach(dossiers) { d in section(d) }
            }
        }
        .navigationTitle("Casier et portfolio")
        .fileExporter(isPresented: $enregistrement, document: exporte, contentType: .data, defaultFilename: nomExporte) { r in
            if case .success = r { message = "« \(nomExporte) » enregistré." }
        }
        .sheet(isPresented: $verser) {
            NavigationStack {
                List {
                    RechercheEspaces(modele: modele) { r in
                        guard !r.dossier else { return }
                        verser = false
                        agir("Ajouté au portfolio, visible de vous seul.") { try await modele.client!.verserAuPortfolio(r.id, titre: r.nom) }
                    }
                }
                .navigationTitle("Ajouter un travail")
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Fermer") { verser = false } } }
            }
        }
    }

    private func charger() async throws -> [DossierCasier] {
        let client = modele.client!
        var qui: [(String?, String)] = [(nil, "")]
        if profil == .famille { qui = try await client.mesEnfants().map { ($0.id, $0.prenom) } }
        var tout: [DossierCasier] = []
        for (enfant, prenom) in qui {
            let remises = try await siPermis { try await client.casierRecu(enfant) } ?? []
            let portfolio = try await siPermis { try await client.portfolio(enfant) }
            tout.append(DossierCasier(enfant: enfant, prenom: prenom, remises: remises, portfolio: portfolio))
        }
        return tout
    }

    /// Un refus du serveur se lit comme une rubrique absente ; une panne ou une session perdue reste une erreur.
    private func siPermis<T>(_ lire: () async throws -> T) async throws -> T? {
        do { return try await lire() }
        catch ErreurApi.interdit { return nil }
        catch ErreurApi.introuvable { return nil }
    }

    @ViewBuilder
    private func section(_ d: DossierCasier) -> some View {
        Section(d.enfant == nil ? "Mon casier" : "Remis à \(d.prenom)") {
            if d.remises.isEmpty { Text("Rien pour l'instant.") }
            ForEach(d.remises) { r in
                VStack(alignment: .leading, spacing: 4) {
                    Text(r.nom).font(.headline)
                    Text("De \(r.deNom)" + (r.consigne.map { " · \($0)" } ?? "")).font(.subheadline).foregroundStyle(.secondary)
                    if r.retire { Text("Retiré par l'expéditeur.") }
                    else {
                        Button("Enregistrer") { enregistrer(r.nom) { try await modele.client!.octetsRemise(r.remiseId, enfant: d.enfant) } }
                            .buttonStyle(.borderless)
                    }
                }
            }
        }
        if let p = d.portfolio {
            Section(d.enfant == nil ? "Mon portfolio" : "Portfolio de \(d.prenom)") {
                ForEach(p.propositions) { q in
                    VStack(alignment: .leading) {
                        Text("\(q.deNom) vous propose de garder « \(q.nom) »." + (q.message.map { " « \($0) »" } ?? ""))
                        HStack {
                            Button("Ajouter") { agir("Ajouté, visible de vous seul.") { try await modele.client!.repondrePortfolio(q.id, accepter: true) } }
                            Button("Non merci") { agir("Proposition déclinée.") { try await modele.client!.repondrePortfolio(q.id, accepter: false) } }
                        }
                        .buttonStyle(.borderless)
                    }
                }
                if p.elements.isEmpty { Text("Rien pour l'instant.") }
                ForEach(p.elements) { t in
                    VStack(alignment: .leading, spacing: 4) {
                        Text(t.titre).font(.headline)
                        if let m = t.matiere { Text(m).font(.subheadline).foregroundStyle(.secondary) }
                        Button("Enregistrer") { enregistrer(t.titre) { try await modele.client!.octetsPortfolio(t.id, eleve: d.enfant) } }
                            .buttonStyle(.borderless)
                        if d.enfant == nil {
                            Menu("Qui le voit") {
                                ForEach(Echanges.visibilites, id: \.0) { v in
                                    Button((t.visibilite == v.0 ? "✓ " : "") + v.1) {
                                        agir("Enregistré.") { try await modele.client!.reglerPortfolio(t, visibilite: v.0) }
                                    }
                                }
                                Button("Retirer du portfolio", role: .destructive) {
                                    agir("Retiré du portfolio.") { try await modele.client!.retirerDuPortfolio(t.id) }
                                }
                            }
                        }
                    }
                }
                if d.enfant == nil { Button("Ajouter un travail") { verser = true } }
            }
        }
    }

    private func enregistrer(_ nom: String, _ lire: @escaping () async throws -> Data) {
        Task {
            do {
                exporte = FichierRecu(donnees: try await lire())
                nomExporte = nom
                enregistrement = true
                erreur = nil
            } catch ErreurApi.nonAuthentifie { modele.sessionPerdue() }
            catch { erreur = error.localizedDescription }
        }
    }

    private func agir(_ dit: String, _ action: @escaping () async throws -> Void) {
        Task {
            do { try await action(); message = dit; erreur = nil; version += 1 }
            catch ErreurApi.nonAuthentifie { modele.sessionPerdue() }
            catch { erreur = error.localizedDescription }
        }
    }
}

let ecranCasier = EcranDeclare(.casier) { EcranCasier(modele: $0.modele, profil: $0.espace.profil) }
#endif
