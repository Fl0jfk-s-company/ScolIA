package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.EntreeCarnetOrientation
import fr.scolia.mobile.core.EntretienOrientation
import fr.scolia.mobile.core.NouvelleEntreeCarnetBody
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Orientation
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.RencontreOrientation
import fr.scolia.mobile.core.carnetOrientation
import fr.scolia.mobile.core.ecrireCarnetOrientation
import fr.scolia.mobile.core.entretiensOrientation
import fr.scolia.mobile.core.rencontresOrientation
import fr.scolia.mobile.core.ActiviteEleveOrientation
import fr.scolia.mobile.core.ActiviteEncadree
import fr.scolia.mobile.core.AvisChef
import fr.scolia.mobile.core.ModifEntreeCarnetBody
import fr.scolia.mobile.core.DemandeCorrectionFiche
import fr.scolia.mobile.core.NouveauVoeuParcoursupBody
import fr.scolia.mobile.core.OrientationSuite
import fr.scolia.mobile.core.ParticipantOrientation
import fr.scolia.mobile.core.VoeuParcoursup
import fr.scolia.mobile.core.activitesOrientationEleve
import fr.scolia.mobile.core.avisChefOrientation
import fr.scolia.mobile.core.declarerVoeuParcoursup
import fr.scolia.mobile.core.demandesCorrectionFiche
import fr.scolia.mobile.core.demanderCorrectionFiche
import fr.scolia.mobile.core.ficheAvenir
import fr.scolia.mobile.core.inscrireActiviteOrientation
import fr.scolia.mobile.core.mesEncadrementsOrientation
import fr.scolia.mobile.core.modifierCarnetOrientation
import fr.scolia.mobile.core.participantsOrientation
import fr.scolia.mobile.core.pointerOrientation
import fr.scolia.mobile.core.retirerVoeuParcoursup
import fr.scolia.mobile.core.supprimerCarnetOrientation
import fr.scolia.mobile.core.voeuxParcoursup
import fr.scolia.mobile.core.repondreRencontreOrientation
import kotlinx.coroutines.launch

// Orientation (socle 37) : l'élève, ou la famille pour chacun de ses enfants, suit la rencontre obligatoire (3e, 2de) et
// les entretiens d'orientation. Les points abordés ne sont jamais montrés ; les suites seulement si l'équipe les a partagées.
// Écritures : la famille confirme la date proposée ou la décline avec un motif ; l'élève écrit dans son carnet (le serveur juge). Les fiches de dialogue (vœux, signature, décision) sont en tête. 403 et 404 sans oracle.

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private suspend fun <T> sansOracle(vide: T, lire: suspend () -> T): T = try {
    lire()
} catch (e: ErreurApi.Interdit) {
    vide
} catch (e: ErreurApi.Introuvable) {
    vide
}

val ecranOrientation = EcranDeclare(Orientation.MODULE) { m, c, _ ->
    EcranOrientation(m, c.espace.profil, c.me.eleveId)
}

@Composable
fun EcranOrientation(modele: AppModele, profil: Profil, eleveId: String?) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Orientation")
        if (profil == Profil.PERSONNEL) {
            Encadrements(modele)
            return@Column
        }
        FichesDialogueSection(modele)
        if (profil == Profil.FAMILLE) {
            AvecEnfants(modele) { enfant -> Suivi(modele, profil, enfant.id) }
        } else if (eleveId != null) {
            Suivi(modele, profil, eleveId)
        } else {
            Text("Aucun suivi d'orientation pour ce compte.")
        }
    }
}

@Composable
private fun Suivi(modele: AppModele, profil: Profil, eleve: String) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    Activites(modele, profil, eleve)
    Text("Rencontre obligatoire", style = MaterialTheme.typography.titleSmall)
    Chargeur("orientation-rencontres-$eleve-$version", modele::sessionPerdue, { directe(sansOracle<List<RencontreOrientation>>(emptyList()) { client.rencontresOrientation(eleve) }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucune rencontre prévue.")
        liste.forEach { r ->
            val quand = r.faiteLe ?: r.prevueLe
            Ligne(Orientation.libelleRencontre(r.etat), listOfNotNull(quand?.let { dateFr(it) }, r.motif?.takeIf { it.isNotBlank() }).joinToString(" — ").ifBlank { null })
            if (Orientation.repondable(r, profil)) ReponseRencontre(modele, r) { version++ }
        }
    }
    Text("Entretiens d'orientation", style = MaterialTheme.typography.titleSmall)
    Chargeur("orientation-entretiens-$eleve", modele::sessionPerdue, { directe(sansOracle<List<EntretienOrientation>>(emptyList()) { client.entretiensOrientation(eleve) }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucun entretien.")
        liste.forEach { e ->
            val quand = e.tenuLe ?: e.prevuLe
            Ligne(e.motif, listOfNotNull(quand?.let { dateFr(it) }, e.lieu?.takeIf { it.isNotBlank() }, Orientation.suitesVisibles(e)?.let { "Suites : $it" }).joinToString(" — ").ifBlank { null }, droite = Orientation.libelleEntretien(e.etat))
        }
    }
    Text("Carnet d'orientation", style = MaterialTheme.typography.titleSmall)
    Chargeur("orientation-carnet-$eleve-$version", modele::sessionPerdue, {
        directe(sansOracle<List<EntreeCarnetOrientation>>(emptyList()) { client.carnetOrientation(if (profil == Profil.ELEVE) null else eleve) })
    }) { liste, _ ->
        if (liste.isEmpty()) Text(if (profil == Profil.ELEVE) "Ton carnet est vide." else "Aucune entrée partagée avec la famille.")
        liste.forEach { c ->
            Ligne(c.titre, listOfNotNull(Orientation.libelleNatureCarnet(c.nature), Orientation.libelleVisibiliteCarnet(c.visibilite), c.contenu?.takeIf { it.isNotBlank() }).joinToString(" — "))
            c.commentaires.forEach { Text("« ${it.texte} »", Modifier.padding(start = 8.dp)) }
            if (profil == Profil.ELEVE) GestesEntree(modele, c) { version++ }
        }
    }
    if (profil == Profil.ELEVE) NouvelleEntreeCarnet(modele) { version++ }
    Parcoursup(modele, profil, eleve)
}

/** Confirmer la date proposée, ou la décliner : le refus demande un motif. Clé d'idempotence par rencontre et par réponse. */
@Composable
private fun ReponseRencontre(modele: AppModele, r: RencontreOrientation, apres: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var refus by remember { mutableStateOf(false) }
    var motif by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }

    fun gerer(e: Exception) {
        when (e) {
            is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
            is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(e.message)
            is ErreurApi.HorsLigne -> erreur = "Pas de réseau : ta réponse n'est pas partie. Réessaie, elle ne sera pas envoyée deux fois."
            else -> erreur = e.message
        }
    }

    fun envoyer(accepte: Boolean) {
        envoi = true
        erreur = null
        portee.launch {
            try {
                modele.cles.executer("orientation-rencontre:${r.id}:${if (accepte) "oui" else "non"}") { k ->
                    client.repondreRencontreOrientation(r.id, accepte, if (accepte) null else motif, k)
                }
                apres()
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: Exception) {
                gerer(x)
            } finally {
                envoi = false
            }
        }
    }

    MessageErreur(erreur)
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(onClick = { envoyer(true) }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("orientation-oui-${r.id}")) { Text("Je confirme") }
        OutlinedButton(onClick = { refus = !refus }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("orientation-non-${r.id}")) { Text("Cette date ne convient pas") }
    }
    if (refus) {
        OutlinedTextField(
            value = motif, onValueChange = { motif = it }, label = { Text("Pourquoi (obligatoire)") },
            modifier = Modifier.fillMaxWidth().testTag("orientation-motif-${r.id}"),
        )
        Button(onClick = { envoyer(false) }, enabled = !envoi && Orientation.motifValide(motif), modifier = Modifier.heightIn(min = 48.dp).testTag("orientation-refus-${r.id}")) { Text("Envoyer mon refus") }
    }
}

/** L'élève écrit dans son carnet : nature, visibilité (prérégler « équipe »), titre, contenu. Clé d'idempotence par saisie. */
@Composable
private fun NouvelleEntreeCarnet(modele: AppModele, apres: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var nature by remember { mutableStateOf("reflexion") }
    var visibilite by remember { mutableStateOf("partagee_equipe") }
    var titre by remember { mutableStateOf("") }
    var contenu by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }

    Text("Ajouter à mon carnet", style = MaterialTheme.typography.titleSmall)
    MessageErreur(erreur)
    Orientation.NATURES_CARNET.forEach { (code, libelle) ->
        FilterChip(selected = nature == code, onClick = { nature = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp).testTag("carnet-nature-$code"))
    }
    OutlinedTextField(value = titre, onValueChange = { titre = it }, label = { Text("Titre") }, modifier = Modifier.fillMaxWidth().testTag("carnet-titre"))
    OutlinedTextField(value = contenu, onValueChange = { contenu = it }, label = { Text("Ce que je veux noter (facultatif)") }, modifier = Modifier.fillMaxWidth().testTag("carnet-contenu"))
    Text("Visible par")
    Orientation.VISIBILITES_CARNET.forEach { (code, libelle) ->
        FilterChip(selected = visibilite == code, onClick = { visibilite = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp).testTag("carnet-visibilite-$code"))
    }
    Button(
        onClick = {
            val corps = NouvelleEntreeCarnetBody(nature, titre.trim(), contenu.trim().ifEmpty { null }, visibilite)
            envoi = true
            erreur = null
            portee.launch {
                try {
                    modele.cles.executer("orientation-carnet:$nature:$visibilite:${corps.titre}:${corps.contenu ?: ""}") { k -> client.ecrireCarnetOrientation(corps, k) }
                    titre = ""
                    contenu = ""
                    apres()
                } catch (x: kotlinx.coroutines.CancellationException) {
                    throw x
                } catch (x: Exception) {
                    when (x) {
                        is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
                        is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(x.message)
                        is ErreurApi.HorsLigne -> erreur = "Pas de réseau : ton entrée n'est pas partie. Réessaie, elle ne sera pas enregistrée deux fois."
                        else -> erreur = x.message
                    }
                } finally {
                    envoi = false
                }
            }
        },
        enabled = !envoi && Orientation.entreeValide(titre, contenu),
        modifier = Modifier.heightIn(min = 48.dp).testTag("carnet-envoyer"),
    ) { Text("Ajouter") }
}

/** Un geste d'écriture : clé d'idempotence par intention, erreurs traduites, puis relecture. */
@Composable
private fun rememberGeste(modele: AppModele, apres: () -> Unit): Triple<Boolean, String?, (String, suspend (String) -> Unit) -> Unit> {
    val portee = rememberCoroutineScope()
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val lancer: (String, suspend (String) -> Unit) -> Unit = { intention, action ->
        envoi = true
        erreur = null
        portee.launch {
            try {
                modele.cles.executer(intention) { k -> action(k) }
                apres()
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: Exception) {
                when (x) {
                    is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
                    is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(x.message)
                    is ErreurApi.HorsLigne -> erreur = "Pas de réseau : rien n'est parti. Réessaie, rien ne sera enregistré deux fois."
                    else -> erreur = x.message
                }
            } finally {
                envoi = false
            }
        }
    }
    return Triple(envoi, erreur, lancer)
}

@Composable
private fun Activites(modele: AppModele, profil: Profil, eleve: String) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    val (envoi, erreur, lancer) = rememberGeste(modele) { version++ }
    Text("Activités d'orientation", style = MaterialTheme.typography.titleSmall)
    MessageErreur(erreur)
    Chargeur("orientation-activites-$eleve-$version", modele::sessionPerdue, { directe(sansOracle<List<ActiviteEleveOrientation>>(emptyList()) { client.activitesOrientationEleve(eleve) }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucune activité pour le moment.")
        liste.forEach { a ->
            Ligne(a.titre, listOfNotNull(dateFr(a.debut), a.lieu?.takeIf { it.isNotBlank() }, a.description?.takeIf { it.isNotBlank() }).joinToString(" — "), droite = OrientationSuite.etatInscription(a))
            if (OrientationSuite.inscriptible(a, profil)) {
                val inscrit = a.inscription != null
                OutlinedButton(
                    onClick = { lancer("orientation-activite:${a.id}:${if (inscrit) "non" else "oui"}") { k -> client.inscrireActiviteOrientation(eleve, a.id, !inscrit, k) } },
                    enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("orientation-activite-${a.id}"),
                ) { Text(if (inscrit) "Me désinscrire" else "M'inscrire") }
            }
        }
    }
}

/** L'encadrant d'une activité pointe les présences (ORI-126). */
@Composable
private fun Encadrements(modele: AppModele) {
    val client = modele.client!!
    var choisie by remember { mutableStateOf<String?>(null) }
    Text("Activités que j'encadre", style = MaterialTheme.typography.titleSmall)
    Chargeur("orientation-encadrements", modele::sessionPerdue, { directe(sansOracle<List<ActiviteEncadree>>(emptyList()) { client.mesEncadrementsOrientation() }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucune activité à pointer.")
        liste.forEach { a ->
            Ligne(a.titre, listOfNotNull(dateFr(a.debut), a.lieu?.takeIf { it.isNotBlank() }).joinToString(" — "), droite = "${a.participants} élève(s)")
            OutlinedButton(onClick = { choisie = if (choisie == a.id) null else a.id }, modifier = Modifier.heightIn(min = 48.dp).testTag("orientation-pointer-${a.id}")) {
                Text(if (choisie == a.id) "Fermer" else "Pointer les présences")
            }
            if (choisie == a.id) Pointage(modele, a.id)
        }
    }
}

@Composable
private fun Pointage(modele: AppModele, activite: String) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    val (envoi, erreur, lancer) = rememberGeste(modele) { version++ }
    MessageErreur(erreur)
    Chargeur("orientation-participants-$activite-$version", modele::sessionPerdue, { directe(sansOracle<List<ParticipantOrientation>>(emptyList()) { client.participantsOrientation(activite) }) }) { liste, _ ->
        liste.filter { it.inscription != "attente" }.forEach { p ->
            Ligne("${p.nom} ${p.prenom}", null, droite = OrientationSuite.libellePresence(p.presence))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OrientationSuite.PRESENCES.forEach { (code, libelle) ->
                    FilterChip(
                        selected = p.presence == code, enabled = !envoi,
                        onClick = { lancer("orientation-presence:$activite:${p.eleveId}:$code:${p.presence}") { k -> client.pointerOrientation(activite, p.eleveId, code, k) } },
                        label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp).testTag("orientation-presence-${p.eleveId}-$code"),
                    )
                }
            }
        }
    }
}

/** Modifier ou supprimer une entrée de son carnet. */
@Composable
private fun GestesEntree(modele: AppModele, e: EntreeCarnetOrientation, apres: () -> Unit) {
    val client = modele.client!!
    var ouvert by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var titre by remember { mutableStateOf(e.titre) }
    var contenu by remember { mutableStateOf(e.contenu ?: "") }
    var visibilite by remember { mutableStateOf(e.visibilite) }
    val (envoi, erreur, lancer) = rememberGeste(modele, apres)
    OutlinedButton(onClick = { ouvert = !ouvert }, modifier = Modifier.heightIn(min = 48.dp).testTag("carnet-modifier-${e.id}")) { Text(if (ouvert) "Fermer" else "Modifier") }
    if (!ouvert) return
    MessageErreur(erreur)
    OutlinedTextField(value = titre, onValueChange = { titre = it }, label = { Text("Titre") }, modifier = Modifier.fillMaxWidth())
    OutlinedTextField(value = contenu, onValueChange = { contenu = it }, label = { Text("Texte") }, modifier = Modifier.fillMaxWidth())
    Orientation.VISIBILITES_CARNET.forEach { (code, libelle) ->
        FilterChip(selected = visibilite == code, onClick = { visibilite = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp))
    }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(
            onClick = {
                val corps = ModifEntreeCarnetBody(titre.trim(), contenu.trim().ifEmpty { null }, visibilite, e.version)
                lancer("carnet-modif:${e.id}:${e.version}:${corps.titre}:${corps.contenu ?: ""}:$visibilite") { k -> client.modifierCarnetOrientation(e.id, corps, k) }
            },
            enabled = !envoi && Orientation.entreeValide(titre, contenu), modifier = Modifier.heightIn(min = 48.dp),
        ) { Text("Enregistrer") }
        OutlinedButton(
            onClick = { if (confirmer) lancer("carnet-suppr:${e.id}") { k -> client.supprimerCarnetOrientation(e.id, k) } else confirmer = true },
            enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("carnet-supprimer-${e.id}"),
        ) { Text(if (confirmer) "Confirmer la suppression" else "Supprimer") }
    }
}

/** Demande de correction de la fiche Avenir par l'élève, et les réponses reçues. */
@Composable
private fun CorrectionFiche(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var texte by remember { mutableStateOf("") }
    val (envoi, erreur, lancer) = rememberGeste(modele) {
        texte = ""
        version++
    }
    MessageErreur(erreur)
    Chargeur("orientation-correction-$version", modele::sessionPerdue, { directe(sansOracle<List<DemandeCorrectionFiche>>(emptyList()) { client.demandesCorrectionFiche() }) }) { demandes, _ ->
        demandes.forEach { Ligne(it.texte, it.reponse?.let { r -> "Réponse : $r" } ?: "En attente de réponse") }
    }
    OutlinedTextField(value = texte, onValueChange = { texte = it }, label = { Text("Correction demandée") }, modifier = Modifier.fillMaxWidth().testTag("fiche-correction"))
    Button(
        onClick = {
            val t = texte.trim()
            lancer("fiche-correction:$t") { k -> client.demanderCorrectionFiche(t, k) }
        },
        enabled = !envoi && texte.isNotBlank() && texte.length <= 1000, modifier = Modifier.heightIn(min = 48.dp),
    ) { Text("Demander une correction") }
}

/** Parcoursup : vœux que l'élève choisit de déclarer (facultatif), puis fiche Avenir et avis à partir de la date nationale. */
@Composable
private fun Parcoursup(modele: AppModele, profil: Profil, eleve: String) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var type by remember { mutableStateOf("licence") }
    var formation by remember { mutableStateOf("") }
    var etablissement by remember { mutableStateOf("") }
    val (envoi, erreur, lancer) = rememberGeste(modele) {
        formation = ""
        etablissement = ""
        version++
    }
    Text("Parcoursup", style = MaterialTheme.typography.titleSmall)
    MessageErreur(erreur)
    Chargeur("orientation-psup-$eleve-$version", modele::sessionPerdue, { directe(sansOracle<List<VoeuParcoursup>>(emptyList()) { client.voeuxParcoursup(eleve) }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucun vœu déclaré (la déclaration est facultative).")
        liste.forEach { v ->
            Ligne(v.formation, v.etablissement)
            if (profil == Profil.ELEVE) {
                OutlinedButton(onClick = { lancer("psup-retrait:${v.id}") { k -> client.retirerVoeuParcoursup(v.id, k) } }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retirer") }
            }
        }
    }
    Chargeur("orientation-fiche-$eleve", modele::sessionPerdue, { directe(sansOracle<List<Pair<String, String>>>(emptyList()) {
        client.ficheAvenir(eleve)?.valeurs?.map { it.libelle to (it.texte ?: "") } ?: emptyList()
    }) }) { fiche, _ ->
        if (fiche.isNotEmpty()) Text("Fiche Avenir")
        fiche.forEach { (libelle, texte) -> Ligne(libelle, texte) }
        if (fiche.isNotEmpty() && profil == Profil.ELEVE) CorrectionFiche(modele)
    }
    Chargeur("orientation-avis-$eleve", modele::sessionPerdue, { directe(sansOracle<List<AvisChef>>(emptyList()) { client.avisChefOrientation(eleve) }) }) { avis, _ ->
        avis.forEach { Ligne(it.formation, "Avis du chef d'établissement : ${it.avis}") }
    }
    if (profil == Profil.ELEVE) {
        Text("Déclarer un vœu (facultatif)")
        OrientationSuite.TYPES_FORMATION.forEach { (code, libelle) ->
            FilterChip(selected = type == code, onClick = { type = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp))
        }
        OutlinedTextField(value = formation, onValueChange = { formation = it }, label = { Text("Formation") }, modifier = Modifier.fillMaxWidth().testTag("psup-formation"))
        OutlinedTextField(value = etablissement, onValueChange = { etablissement = it }, label = { Text("Établissement (facultatif)") }, modifier = Modifier.fillMaxWidth())
        Button(
            onClick = {
                val corps = NouveauVoeuParcoursupBody(type, formation.trim(), etablissement.trim().ifEmpty { null })
                lancer("psup-voeu:$type:${corps.formation}:${corps.etablissement ?: ""}") { k -> client.declarerVoeuParcoursup(corps, k) }
            },
            enabled = !envoi && formation.isNotBlank() && formation.length <= 200, modifier = Modifier.heightIn(min = 48.dp).testTag("psup-envoyer"),
        ) { Text("Déclarer ce vœu") }
    }
}
