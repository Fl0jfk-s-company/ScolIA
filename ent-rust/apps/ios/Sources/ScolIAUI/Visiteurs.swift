#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranVisiteurs = EcranDeclare(.visiteurs) { EcranVisiteurs(modele: $0.modele) }

/// Accueil, registre des visiteurs (socle 14, lot AC7), miroir de `Visiteurs.kt` : qui est dans l'établissement,
/// enregistrer une arrivée en quelques gestes, noter un départ. Relecture du registre, export et remise d'un élève
/// restent sur le web (D-003). Noms d'adultes : lecture directe, aucune copie sur l'appareil. Écriture après confirmation.
struct EcranVisiteurs: View {
    let modele: AppModele
    @State private var formulaire = false
    @State private var rechargement = 0
    @State private var depart: VisiteAccueil?
    @State private var envoiDepart = false
    @State private var erreurDepart: String?
    @State private var info: String?

    var body: some View {
        Group {
            if formulaire {
                FormulaireArrivee(modele: modele, annuler: { formulaire = false }) { v in
                    formulaire = false
                    info = "Arrivée enregistrée : \(Visiteurs.identite(v)), \(Visiteurs.heure(v.arriveeLe))."
                    rechargement += 1
                }
            } else {
                liste
            }
        }
        .navigationTitle("Visiteurs")
    }

    private var liste: some View {
        Form {
            if let i = info {
                Section { Text(i).accessibilityAddTraits(.updatesFrequently) }
            }
            Section {
                Button("Enregistrer une arrivée") { info = nil; erreurDepart = nil; formulaire = true }
                if let e = erreurDepart { MessageErreur(texte: e) }
            }
            Chargeur(modele: modele, cle: "visiteurs-presents#\(rechargement)", charger: {
                direct(try await modele.client!.visiteursPresents())
            }) { p, recharger in
                Section((p.personnes ?? 0) == 0 ? "Aucun visiteur dans l'établissement" : "Dans l'établissement : \(p.personnes ?? 0) personne\((p.personnes ?? 0) > 1 ? "s" : "")") {
                    ForEach(p.visites ?? []) { v in
                        HStack {
                            Ligne(titre: Visiteurs.identite(v), detail: "\(Visiteurs.detail(v)) · arrivé à \(Visiteurs.heure(v.arriveeLe))")
                            Spacer()
                            Button("Départ") { erreurDepart = nil; depart = v }
                                .buttonStyle(.bordered)
                        }
                    }
                    Button("Actualiser") { recharger() }
                }
                if let oublies = p.departNonEnregistre, !oublies.isEmpty {
                    Section("Départ non enregistré") {
                        Text("Ces visites sont ouvertes depuis plus de 18 h : elles ne sont plus comptées sur site. L'heure réelle de départ se régularise sur le web.")
                            .font(Academie.police(.footnote))
                        ForEach(oublies) { v in
                            Ligne(titre: Visiteurs.identite(v), detail: "\(Visiteurs.detail(v)) · arrivé à \(Visiteurs.heure(v.arriveeLe))")
                        }
                    }
                }
            }
        }
        .confirmationDialog("Noter le départ ?", isPresented: Binding(get: { depart != nil }, set: { if !$0 && !envoiDepart { depart = nil } }), titleVisibility: .visible) {
            Button("Noter le départ") {
                guard let v = depart else { return }
                envoiDepart = true
                erreurDepart = nil
                Task { @MainActor in
                    defer { envoiDepart = false; depart = nil }
                    do {
                        _ = try await modele.cles.executer(Visiteurs.intentionDepart(v.id)) { k in try await modele.client!.enregistrerDepart(v.id, cle: k) }
                        info = "Départ enregistré : \(Visiteurs.identite(v))."
                        rechargement += 1
                    } catch ErreurApi.nonAuthentifie {
                        modele.sessionPerdue()
                    } catch ErreurApi.appliTropAncienne(let m) {
                        modele.miseAJourRequise = m
                    } catch ErreurApi.horsLigne {
                        erreurDepart = "La connexion a échoué : le départ n'est peut-être pas noté. Actualisez la liste avant de recommencer."
                    } catch {
                        erreurDepart = error.localizedDescription
                        rechargement += 1
                    }
                }
            }
        } message: {
            if let v = depart { Text("\(Visiteurs.identite(v)) quitte l'établissement maintenant. L'heure est celle du serveur et ne se modifie pas ici.") }
        }
    }
}

private struct FormulaireArrivee: View {
    let modele: AppModele
    let annuler: () -> Void
    let fait: (VisiteAccueil) -> Void
    @State private var nom = ""
    @State private var prenom = ""
    @State private var organisme = ""
    @State private var motif = "rendez_vous"
    @State private var service = ""
    @State private var badge = ""
    @State private var pieceVue = false
    @State private var accompagnants = ""
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?

    private var erreurs: [String] {
        [Visiteurs.erreurNom(nom), Visiteurs.erreurPrenom(prenom), Visiteurs.erreurOrganisme(organisme),
         Visiteurs.erreurService(service), Visiteurs.erreurBadge(badge), Visiteurs.erreurAccompagnants(accompagnants)].compactMap { $0 }
    }

    private func champ(_ titre: String, _ texte: Binding<String>, _ e: String?) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            TextField(titre, text: texte)
            if tente, let e { Text(e).font(Academie.police(.footnote)).foregroundStyle(.red) }
        }
    }

    var body: some View {
        Form {
            Section {
                Text("L'heure d'arrivée est celle du serveur. Ne notez jamais de numéro de pièce d'identité : indiquez seulement qu'elle a été vue.")
                    .font(Academie.police(.subheadline))
            }
            Section("Le visiteur") {
                champ("Nom", $nom, Visiteurs.erreurNom(nom))
                champ("Prénom", $prenom, Visiteurs.erreurPrenom(prenom))
                champ("Organisme (facultatif)", $organisme, Visiteurs.erreurOrganisme(organisme))
                Toggle("Pièce d'identité vue", isOn: $pieceVue)
                champ("Accompagnants (facultatif)", $accompagnants, Visiteurs.erreurAccompagnants(accompagnants))
                    .keyboardType(.numberPad)
                champ("Numéro de badge (facultatif)", $badge, Visiteurs.erreurBadge(badge))
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
            }
            Section("La visite") {
                Picker("Motif", selection: $motif) {
                    ForEach(Visiteurs.motifs, id: \.self) { Text(Visiteurs.libelleMotif($0)).tag($0) }
                }
                champ("Personne ou service visité", $service, Visiteurs.erreurService(service))
            }
            Section {
                if let e = erreur { MessageErreur(texte: e) }
                Button("Enregistrer l'arrivée") {
                    tente = true
                    if erreurs.isEmpty { confirmer = true }
                }
                .disabled(envoi)
                Button("Annuler", role: .cancel) { annuler() }.disabled(envoi)
            }
        }
        .confirmationDialog("Enregistrer l'arrivée ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Enregistrer") {
                let c = Visiteurs.corps(nom: nom, prenom: prenom, organisme: organisme, motif: motif, service: service, badge: badge, pieceVue: pieceVue, accompagnants: accompagnants)
                envoi = true
                erreur = nil
                Task { @MainActor in
                    defer { envoi = false }
                    do {
                        let v = try await modele.cles.executer(Visiteurs.intention(c)) { k in try await modele.client!.enregistrerArrivee(c, cle: k) }
                        fait(v)
                    } catch ErreurApi.nonAuthentifie {
                        modele.sessionPerdue()
                    } catch ErreurApi.appliTropAncienne(let m) {
                        modele.miseAJourRequise = m
                    } catch ErreurApi.horsLigne {
                        erreur = Visiteurs.messageCoupure
                    } catch {
                        erreur = error.localizedDescription
                    }
                }
            }
        } message: {
            let c = Visiteurs.corps(nom: nom, prenom: prenom, organisme: organisme, motif: motif, service: service, badge: badge, pieceVue: pieceVue, accompagnants: accompagnants)
            Text("\(c.prenom) \(c.nom) · \(Visiteurs.libelleMotif(c.motif)) · pour \(c.serviceVisite ?? "") · \(c.pieceVerifiee ? "pièce vue" : "pièce non vue")")
        }
    }
}
#endif
