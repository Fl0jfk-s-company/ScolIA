#if os(iOS)
import ScolIACore
import SwiftUI

// Inclusion (socle 35, IN10a), miroir d'`Inclusion.kt` (écrans). Aménagements et notes d'accompagnement = santé
// indirecte : lus à chaque ouverture auprès du serveur (jamais via le cache hors ligne), aucun rafraîchissement
// automatique (chaque lecture est tracée), texte de note effacé à la fermeture, contenu masqué pendant une
// recopie d'écran. Le serveur décide de tout ; un 403 se lit « information non disponible ».

private let indisponible = "Information non disponible."

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// 403 et 404 : pas d'oracle d'existence, un message neutre et une liste vide.
private func ouvertSinon<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

/// Masque le contenu quand l'écran est recopié ou enregistré.
private struct MasqueCapture: ViewModifier {
    @State private var capture = UIScreen.main.isCaptured
    func body(content: Content) -> some View {
        content
            .overlay { if capture { Color(.systemBackground).ignoresSafeArea().overlay { Text("Contenu masqué pendant la recopie de l'écran.").padding() } } }
            .onReceive(NotificationCenter.default.publisher(for: UIScreen.capturedDidChangeNotification)) { _ in capture = UIScreen.main.isCaptured }
    }
}

extension View {
    /// Masque le contenu pendant une recopie d'écran (aussi utilisé par `InclusionIn10b.swift`).
    func masqueSiCapture() -> some View { modifier(MasqueCapture()) }
}

// MARK: - AESH : mes élèves accompagnés

struct EcranMesAccompagnes: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "mes-accompagnes", charger: { direct(try await ouvertSinon([MonAccompagne]()) { try await modele.client!.mesAccompagnes() }) }) { liste, _ in
                if liste.isEmpty { Text("Aucun élève accompagné.") }
                ForEach(liste) { a in
                    NavigationLink {
                        DetailAccompagne(modele: modele, accompagne: a)
                    } label: {
                        Ligne(titre: "\(a.prenom) \(a.nom)", detail: Inclusion.libelleType(a.typeAccompagnement))
                    }
                }
            }
        }
        .navigationTitle("Mes élèves")
        .masqueSiCapture()
    }
}

private struct DetailAccompagne: View {
    let modele: AppModele
    let accompagne: MonAccompagne
    @State private var texte = ""
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var version = 0

    private var erreurTexte: String? { Inclusion.erreurNote(texte) }

    var body: some View {
        Form {
            Section {
                Text(Inclusion.libelleType(accompagne.typeAccompagnement))
                ForEach(Array(accompagne.plages.enumerated()), id: \.offset) { Text(Inclusion.libellePlage($0.element)) }
            }
            if !accompagne.mesures.isEmpty {
                Section("Mesures à appliquer") {
                    ForEach(accompagne.mesures, id: \.code) { Text("• \($0.libelle)") }
                }
            }
            Section("Ajouter une note") {
                TextField("Note (\(Inclusion.noteMax) caractères au plus)", text: $texte, axis: .vertical).lineLimit(3...8)
                Text(tente ? (erreurTexte ?? "") : "Décrivez les faits, sans nommer de trouble ni de diagnostic.")
                    .font(Academie.police(.footnote)).foregroundStyle(tente && erreurTexte != nil ? .red : .secondary)
                if let e = erreur { MessageErreur(texte: e) }
                Button("Enregistrer la note") {
                    tente = true
                    if erreurTexte == nil { confirmer = true }
                }
                .disabled(envoi)
            }
            Section("Mes notes") {
                Chargeur(modele: modele, cle: "notes-\(accompagne.accompagnementId)#\(version)", charger: {
                    direct(try await ouvertSinon([NoteAccompagnement]()) { try await modele.client!.notesAccompagnement(accompagne.accompagnementId) })
                }) { notes, _ in
                    if notes.isEmpty { Text("Aucune note.") }
                    ForEach(notes) { n in Ligne(titre: n.texte, detail: "Le \(dateFr(n.creeLe))") }
                }
            }
        }
        .confirmationDialog("Enregistrer cette note ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Enregistrer") {
                let corps = Inclusion.corpsNote(texte)
                envoi = true
                erreur = nil
                Task { @MainActor in
                    defer { envoi = false }
                    do {
                        _ = try await modele.cles.executer(Inclusion.intentionNote(accompagne.accompagnementId, corps)) { k in
                            try await modele.client!.noterAccompagnement(accompagne.accompagnementId, corps, cle: k)
                        }
                        texte = ""
                        tente = false
                        version += 1
                    } catch ErreurApi.nonAuthentifie {
                        modele.sessionPerdue()
                    } catch ErreurApi.appliTropAncienne(let m) {
                        modele.miseAJourRequise = m
                    } catch ErreurApi.horsLigne {
                        erreur = Inclusion.messageCoupureNote
                    } catch ErreurApi.interdit {
                        texte = ""
                        erreur = "Cet accompagnement n'est plus ouvert."
                    } catch {
                        // Refus du serveur (ex. 422 « sans nommer de trouble ») : texte conservé pour correction.
                        erreur = error.localizedDescription
                    }
                }
            }
        } message: {
            Text("Elle sera ajoutée au dossier d'accompagnement de \(accompagne.prenom) \(accompagne.nom), sans modification possible.")
        }
        .navigationTitle("\(accompagne.prenom) \(accompagne.nom)")
        .masqueSiCapture()
    }
}

// MARK: - Élève et famille : mes aménagements

struct EcranMesAmenagements: View {
    let modele: AppModele
    let me: Me
    let espace: Espace

    var body: some View {
        Group {
            switch espace.profil {
            case .eleve:
                if let id = me.eleveId { ListeAmenagements(modele: modele, eleveId: id, famille: false) } else { Text("Compte élève non lié.") }
            case .famille:
                AvecEnfants(modele: modele) { e in ListeAmenagements(modele: modele, eleveId: e.id, famille: true) }
            case .personnel:
                Text(indisponible)
            }
        }
        .navigationTitle("Mes aménagements")
        .masqueSiCapture()
    }
}

private struct ListeAmenagements: View {
    let modele: AppModele
    let eleveId: String
    let famille: Bool

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "mes-mesures-\(eleveId)", charger: { direct(try await ouvertSinon([MaMesure]()) { try await modele.client!.mesMesures(eleveId) }) }) { liste, recharger in
                if liste.isEmpty { Text("Aucun aménagement à afficher.") }
                ForEach(liste, id: \.code) { m in
                    VStack(alignment: .leading) {
                        Ligne(titre: m.libelle, detail: m.explication.isEmpty ? nil : m.explication)
                        // L'avis de l'élève n'est jamais rendu à sa famille (confidentialité de l'élève).
                        if !famille, let avis = m.avis, !avis.isEmpty { Text("Mon avis : \(Inclusion.libelleAvis(avis))").font(Academie.police(.subheadline)) }
                        // Seul l'élève donne son avis (INC-283) ; le serveur refuse tout autre appelant.
                        if !famille { AvisEleve(modele: modele, eleveId: eleveId, mesure: m, recharger: recharger) }
                    }
                }
            }
            if famille { PersonneDeConfiance(modele: modele, eleveId: eleveId) }
        }
    }
}

/// « Cette mesure m'aide / me gêne / je ne sais pas » : trois touches, le dernier avis fait foi côté serveur.
private struct AvisEleve: View {
    let modele: AppModele
    let eleveId: String
    let mesure: MaMesure
    let recharger: () -> Void
    @State private var envoi = false
    @State private var message: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("Cette mesure, pour moi :").font(Academie.police(.caption))
            ForEach(Inclusion.avis, id: \.self) { avis in
                Button(Inclusion.libelleAvis(avis)) { donner(avis) }
                    .buttonStyle(.bordered)
                    .disabled(envoi)
                    .accessibilityIdentifier("avis-\(mesure.code)-\(avis)")
            }
            if let message { Text(message).foregroundStyle(.red).font(Academie.police(.caption)) }
        }
    }

    private func donner(_ avis: String) {
        envoi = true
        message = nil
        Task {
            do {
                _ = try await modele.client!.donnerRetour(DonnerRetourBody(eleveId: eleveId, code: mesure.code, avis: avis))
                recharger()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch is CancellationError {
            } catch {
                message = "Ton avis n'est pas parti. Réessaie."
            }
            envoi = false
        }
    }
}

// MARK: - Professeur : aménagements d'un élève de la fiche d'appel

/// Bouton « Aménagements » d'une ligne d'appel. L'ouverture vaut accusé de lecture (INC-164) : une confirmation évite
/// l'accusé par une touche accidentelle. Le serveur décide ; 403 et liste vide se lisent sans révéler d'existence.
struct BoutonAmenagements: View {
    let modele: AppModele
    let eleveId: String
    let nom: String
    var libelle = "Aménagements"
    /// Appelé quand l'accusé de lecture est fait : la liste appelante se met à jour.
    var apres: () -> Void = {}
    @State private var confirmer = false
    @State private var resultat = false
    @State private var mesures: [String]?
    @State private var chargement = false

    var body: some View {
        Button(libelle) { confirmer = true }
            .buttonStyle(.borderless)
            .disabled(chargement)
            .confirmationDialog("Ouvrir les aménagements ?", isPresented: $confirmer, titleVisibility: .visible) {
                Button("Ouvrir") {
                    chargement = true
                    Task { @MainActor in
                        defer { chargement = false }
                        do {
                            mesures = try await modele.client!.lireMesures(eleveId).map(\.libelle)
                        } catch ErreurApi.nonAuthentifie {
                            modele.sessionPerdue()
                            return
                        } catch ErreurApi.introuvable {
                            mesures = [] // aucun aménagement en vigueur : cas normal
                        } catch {
                            mesures = nil // 403 ou erreur : « information non disponible »
                        }
                        resultat = true
                        if mesures != nil { apres() }
                    }
                }
            } message: {
                Text("L'ouverture est enregistrée : vous attestez avoir pris connaissance des aménagements de \(nom).")
            }
            .alert("Aménagements de \(nom)", isPresented: $resultat) {
                Button("Fermer", role: .cancel) { mesures = nil }
            } message: {
                if let l = mesures {
                    Text(l.isEmpty ? "Aucun aménagement en vigueur." : l.map { "• \($0)" }.joined(separator: "\n"))
                } else {
                    Text(indisponible)
                }
            }
    }
}
#endif
