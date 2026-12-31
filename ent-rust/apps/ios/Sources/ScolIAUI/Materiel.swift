#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Matériel (socle 44, lot M6), miroir de `Materiel.kt` : scanner l'étiquette d'un objet (code `MAT:<étiquette>`),
/// signaler une panne en deux gestes et suivre ses demandes. Prêts, inventaire et file de suivi restent sur le web
/// (D-003). Envoi après confirmation.
struct EcranMateriel: View {
    let modele: AppModele
    @State private var saisie = ""
    @State private var bien: BienScanne?
    @State private var autreLieu = false
    @State private var lieu = ""
    @State private var salle: String?
    @State private var nature = "panne"
    @State private var urgence = "normale"
    @State private var descriptionSaisie = ""
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var recherche = false
    @State private var scanner = false
    @State private var erreur: String?
    @State private var recue: DemandeMateriel?
    @State private var rechargement = 0

    private var cible: Bool { bien != nil || autreLieu }
    private var erreurDescription: String? { Materiel.erreurDescription(descriptionSaisie) }
    private var erreurLieu: String? { autreLieu && salle == nil ? Materiel.erreurLieu(lieu) : nil }

    private func chercher(_ etiquette: String) {
        recherche = true
        erreur = nil
        Task { @MainActor in
            defer { recherche = false }
            do {
                bien = try await modele.client!.bienParEtiquette(etiquette)
                autreLieu = false
                recue = nil
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.introuvable {
                erreur = "Aucun objet n'a cette étiquette dans cet établissement."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    private func lire(_ code: String) {
        if let s = Materiel.salleDuCode(code) {
            salle = s
            autreLieu = true
            bien = nil
            recue = nil
            erreur = nil
            return
        }
        if let e = Materiel.etiquetteDuCode(code) { chercher(e) } else { erreur = "Ce code n'est ni une étiquette de matériel ni une salle ScolIA." }
    }

    private func corps() -> SignalementMaterielBody {
        if let b = bien { return Materiel.corpsBien(bienId: b.id, nature: nature, urgence: urgence, description: descriptionSaisie) }
        return Materiel.corpsLieu(lieu: lieu, nature: nature, urgence: urgence, description: descriptionSaisie, salle: salle)
    }

    var body: some View {
        Form {
            Section {
                Text("Scannez le code de la salle ou l'étiquette de l'objet en panne : la demande est transmise à la personne qui s'en occupe.")
                    .font(Academie.police(.subheadline))
            }
            if let r = recue {
                Section {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Demande enregistrée").font(Academie.police(.headline))
                        Text("\(Materiel.libelleNature(r.nature)) · \(Materiel.libelleEtatDemande(r.etat))")
                    }
                    .accessibilityElement(children: .combine)
                }
            }
            if !cible {
                Section("L'objet") {
                    Button("Scanner un code") { scanner = true }
                    TextField("Ou saisissez l'étiquette (ex. INF-014)", text: $saisie)
                        .textInputAutocapitalization(.characters)
                        .autocorrectionDisabled()
                    Button("Chercher") {
                        if let e = Materiel.etiquetteSaisie(saisie) { chercher(e) } else { erreur = "Saisissez l'étiquette (60 caractères au plus)." }
                    }
                    .disabled(recherche || saisie.trimmingCharacters(in: .whitespaces).isEmpty)
                    Button("L'objet n'a pas d'étiquette : signaler un lieu") { autreLieu = true; erreur = nil }
                    if let e = erreur { MessageErreur(texte: e) }
                }
            } else {
                if let b = bien {
                    Section("L'objet") {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(b.libelle).font(Academie.police(.headline))
                            Text("Étiquette \(b.etiquette) · \(Materiel.libelleCategorie(b.categorie))")
                            if let l = b.lieuLibelle { Text("Lieu : \(l)") }
                            Text("État : \(Materiel.libelleEtatBien(b.etat))\(b.prete == true ? " · actuellement prêté" : "")")
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
                Section("Le problème") {
                    if let s = salle { Text("Salle \(s)").font(Academie.police(.headline)) }
                    if autreLieu {
                        TextField(salle == nil ? "Où ? (salle, bâtiment…)" : "Précision sur le lieu (facultatif)", text: $lieu)
                        if tente, let e = erreurLieu { Text(e).font(Academie.police(.footnote)).foregroundStyle(.red) }
                    }
                    Picker("Nature", selection: $nature) {
                        ForEach(Materiel.natures, id: \.self) { Text(Materiel.libelleNature($0)).tag($0) }
                    }
                    Picker("Urgence", selection: $urgence) {
                        ForEach(Materiel.urgences, id: \.self) { Text(Materiel.libelleUrgence($0)).tag($0) }
                    }
                    TextField("Que se passe-t-il ?", text: $descriptionSaisie, axis: .vertical).lineLimit(3...8)
                    if tente, let e = erreurDescription { Text(e).font(Academie.police(.footnote)).foregroundStyle(.red) }
                    if let e = erreur { MessageErreur(texte: e) }
                    Button("Signaler") {
                        tente = true
                        if erreurDescription == nil && erreurLieu == nil { confirmer = true }
                    }
                    .disabled(envoi)
                    Button("Changer d'objet") { bien = nil; autreLieu = false; salle = nil; erreur = nil; tente = false }
                }
            }
            // Inventaire ouvert : on pointe en scannant ; rien sinon, ou sans droit de gestion.
            Chargeur(modele: modele, cle: "materiel-inventaire#\(rechargement)", charger: {
                do {
                    return direct(try await modele.client!.inventairesMateriel().filter { $0.statut == "ouvert" })
                } catch ErreurApi.interdit {
                    return direct([InventaireMateriel]())
                }
            }) { ouverts, _ in
                if let inventaire = ouverts.first {
                    SectionInventaire(modele: modele, inventaire: inventaire) { rechargement += 1 }
                }
            }
            // RSM-171, 172 : la liste de qui répare ; rien si aucune demande ne m'est confiée ou sans accès.
            Chargeur(modele: modele, cle: "materiel-a-traiter#\(rechargement)", charger: {
                do {
                    return direct(try await modele.client!.traitementsMateriel())
                } catch ErreurApi.interdit {
                    return direct([TraitementMateriel]())
                }
            }) { liste, _ in
                if !liste.isEmpty {
                    Section("À traiter") {
                        ForEach(liste) { t in LigneTraitement(modele: modele, t: t) { rechargement += 1 } }
                    }
                }
            }
            Section("Mes demandes") {
                Chargeur(modele: modele, cle: "demandes-materiel#\(rechargement)", charger: {
                    direct(try await modele.client!.mesDemandesMateriel().filter { $0.mienne == true })
                }) { liste, _ in
                    if liste.isEmpty { Text("Vous n'avez rien signalé.") }
                    ForEach(liste) { d in
                        Ligne(titre: "\(Materiel.libelleNature(d.nature)) · \(String(d.description.prefix(80)))",
                              detail: "Le \(dateFr(d.creeLe)) · \(Materiel.libelleEtatDemande(d.etat))")
                        if d.etat == "resolue" {
                            Button("Toujours en panne") {
                                erreur = nil
                                Task { @MainActor in
                                    do {
                                        _ = try await modele.client!.rouvrirDemandeMateriel(id: d.id)
                                        rechargement += 1
                                    } catch ErreurApi.nonAuthentifie {
                                        modele.sessionPerdue()
                                    } catch ErreurApi.appliTropAncienne(let m) {
                                        modele.miseAJourRequise = m
                                    } catch {
                                        erreur = error.localizedDescription
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        .sheet(isPresented: $scanner) {
            ScannerQR(consigne: "Caméra : visez l'étiquette ou le code de la salle") { code in
                scanner = false
                lire(code)
            }
            .ignoresSafeArea()
        }
        .confirmationDialog("Envoyer la demande ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") {
                let c = corps()
                envoi = true
                erreur = nil
                Task { @MainActor in
                    defer { envoi = false }
                    do {
                        recue = try await modele.cles.executer(Materiel.intention(c)) { k in try await modele.client!.signalerMateriel(c, cle: k) }
                        bien = nil
                        autreLieu = false
                        salle = nil
                        saisie = ""
                        lieu = ""
                        descriptionSaisie = ""
                        tente = false
                        rechargement += 1
                    } catch ErreurApi.nonAuthentifie {
                        modele.sessionPerdue()
                    } catch ErreurApi.appliTropAncienne(let m) {
                        modele.miseAJourRequise = m
                    } catch ErreurApi.horsLigne {
                        erreur = Materiel.messageCoupure
                    } catch {
                        erreur = error.localizedDescription
                    }
                }
            }
        } message: {
            let c = corps()
            Text("\(Materiel.libelleNature(c.nature)) (\(Materiel.libelleUrgence(c.urgence).lowercased())) sur \(bien?.libelle ?? c.lieuLibelle ?? "la salle \(c.salleCode ?? "")") : « \(c.description) »")
        }
        .navigationTitle("Matériel")
    }
}

private struct SectionInventaire: View {
    let modele: AppModele
    let inventaire: InventaireMateriel
    let fait: () -> Void
    @State private var saisie = ""
    @State private var message: String?
    @State private var scanner = false

    var body: some View {
        Section("Inventaire : \(inventaire.libelle)") {
            Text("\(inventaire.pointes) pointés sur \(inventaire.attendus)")
            if let message { Text(message) }
            Button("Scanner et pointer") { scanner = true }
                .frame(minHeight: 44)
                .accessibilityIdentifier("materiel-inventaire-scanner")
                .sheet(isPresented: $scanner) {
                    ScannerQR(consigne: "Caméra : visez l'étiquette de l'objet") { code in
                        scanner = false
                        pointer(code)
                    }
                    .ignoresSafeArea()
                }
            TextField("Ou saisissez l'étiquette", text: $saisie).autocorrectionDisabled().frame(minHeight: 44)
            if !saisie.isEmpty { Button("Pointer") { pointer(saisie) }.frame(minHeight: 44) }
        }
    }

    private func pointer(_ brut: String) {
        guard let etiquette = Materiel.etiquetteDuCode(brut) ?? Materiel.etiquetteSaisie(brut) else { return }
        Task { @MainActor in
            do {
                message = try await modele.client!.pointerMateriel(inventaire.id, etiquette).message
                saisie = ""
                fait()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                message = error.localizedDescription
            }
        }
    }
}

private struct LigneTraitement: View {
    let modele: AppModele
    let t: TraitementMateriel
    let fait: () -> Void
    @State private var attente: String
    @State private var temps: String
    @State private var erreur: String?

    init(modele: AppModele, t: TraitementMateriel, fait: @escaping () -> Void) {
        self.modele = modele
        self.t = t
        self.fait = fait
        _attente = State(initialValue: t.attenteMotif ?? "")
        _temps = State(initialValue: t.tempsMinutes.map(String.init) ?? "")
    }

    var body: some View {
        VStack(alignment: .leading) {
            Ligne(titre: "\(t.ou) · \(String(t.description.prefix(80)))",
                  detail: ["urgence \(t.urgence)", t.enRetard ? "en retard" : nil, t.affecteNom.map { "confiée à \($0)" }].compactMap { $0 }.joined(separator: " · "))
            TextField("En attente de (pièce, devis…)", text: $attente).frame(minHeight: 44)
            TextField("Temps passé en minutes", text: $temps).keyboardType(.numberPad).frame(minHeight: 44)
            if let erreur { MessageErreur(texte: erreur) }
            Button("Enregistrer") {
                erreur = nil
                Task { @MainActor in
                    do {
                        try await modele.client!.traiterDemandeMateriel(t.id, t.corps(attente: attente, temps: Int(temps)))
                        fait()
                    } catch ErreurApi.nonAuthentifie {
                        modele.sessionPerdue()
                    } catch ErreurApi.appliTropAncienne(let m) {
                        modele.miseAJourRequise = m
                    } catch {
                        erreur = error.localizedDescription
                    }
                }
            }
            .frame(minHeight: 44)
            .accessibilityIdentifier("materiel-traiter-\(t.id)")
        }
    }
}
#endif
