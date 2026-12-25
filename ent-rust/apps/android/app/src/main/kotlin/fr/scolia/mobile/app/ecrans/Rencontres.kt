package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.CreneauVu
import fr.scolia.mobile.core.EnseignantCreneaux
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_RENCONTRES
import fr.scolia.mobile.core.RencontreFamille
import fr.scolia.mobile.core.VisioRdv
import fr.scolia.mobile.core.rejoindreVisio
import fr.scolia.mobile.core.Rencontres
import fr.scolia.mobile.core.annulerCreneau
import fr.scolia.mobile.core.creneauxRencontre
import fr.scolia.mobile.core.rencontresFamille
import fr.scolia.mobile.core.reserverCreneau
import kotlinx.coroutines.launch

val ecranRencontres = EcranDeclare(MODULE_RENCONTRES) { m, _, _ -> EcranRencontres(m) }

/**
 * Rencontres parents-professeurs (socle 8, S28) : la famille choisit une rencontre ouverte pour son enfant, puis réserve
 * ou annule un créneau avec chaque enseignant. Le serveur juge tout (rencontre ouverte, une seule réservation par heure,
 * créneau déjà pris). Aucune lecture ni écriture ne passe par le cache hors ligne (disponibilités changeantes).
 */
@Composable
fun EcranRencontres(modele: AppModele) {
    val client = modele.client!!
    var ouverte by remember { mutableStateOf<RencontreFamille?>(null) }
    val courante = ouverte
    if (courante != null) {
        EcranCreneaux(modele, courante, retour = { ouverte = null })
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Rencontres parents-professeurs")
        Chargeur(0, modele::sessionPerdue, {
            Lecture(client.rencontresFamille(), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucune rencontre ouverte pour le moment.", Modifier.testTag("rencontres-vide"))
            liste.forEach { r ->
                Card(
                    Modifier.fillMaxWidth().heightIn(min = 72.dp).clickable(role = Role.Button) { ouverte = r }
                        .testTag("rencontre-${r.rencontreId}-${r.eleveId}"),
                ) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(r.titre, style = MaterialTheme.typography.titleMedium)
                        Text("Pour ${r.elevePrenom}" + if (r.classeLibelle.isNotBlank()) " · ${r.classeLibelle}" else "")
                    }
                }
            }
        }
    }
}

private sealed interface Action {
    data class Reserver(val e: EnseignantCreneaux, val c: CreneauVu) : Action
    data class Annuler(val e: EnseignantCreneaux, val c: CreneauVu) : Action
}

@Composable
private fun EcranCreneaux(modele: AppModele, r: RencontreFamille, retour: () -> Unit) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var action by remember { mutableStateOf<Action?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    // Salle de visio ouverte : adresse et jeton rendus par le serveur, gardés en mémoire seulement (jamais sauvegardés).
    var entree by remember { mutableStateOf<VisioRdv.Issue.Entree?>(null) }
    // Salle d'attente : le rendez-vous attendu ; tant que l'écran est ouvert, on redemande à entrer à intervalle régulier.
    var attenteDe by remember { mutableStateOf<String?>(null) }
    val attente = attenteDe != null
    val salle = entree
    if (salle != null) {
        SalleVisio(salle.url, salle.jeton, quitter = { entree = null })
        return
    }

    suspend fun essai(creneauId: String) {
        try {
            when (val i = VisioRdv.issue(client.rejoindreVisio(creneauId))) {
                is VisioRdv.Issue.EnAttente -> attenteDe = creneauId
                is VisioRdv.Issue.Entree -> { attenteDe = null; entree = i }
                is VisioRdv.Issue.Refus -> { attenteDe = null; erreur = i.message }
            }
        } catch (x: ErreurApi.NonAuthentifie) {
            attenteDe = null
            modele.sessionPerdue()
        } catch (x: ErreurApi.AppliTropAncienne) {
            attenteDe = null
            MiseAJour.exiger(x.message)
        } catch (x: kotlinx.coroutines.CancellationException) {
            throw x
        } catch (x: Exception) {
            attenteDe = null
            erreur = VisioRdv.messageErreur(x)
        }
    }

    fun rejoindre(creneauId: String) {
        envoi = true
        erreur = null
        attenteDe = null
        portee.launch {
            try { essai(creneauId) } finally { envoi = false }
        }
    }

    LaunchedEffect(attenteDe) {
        val id = attenteDe ?: return@LaunchedEffect
        // Une nouvelle réponse « attente » garde le même identifiant : c'est la boucle qui relance, pas la clé de l'effet.
        while (attenteDe == id) {
            kotlinx.coroutines.delay(VisioRdv.RELANCE_ATTENTE_MS)
            essai(id)
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Rencontres") }
        Titre(r.titre)
        Text("Rendez-vous pour ${r.elevePrenom}")
        resultat?.let {
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("rencontre-resultat")) {
                Text(it, Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
            }
        }
        MessageErreur(erreur)
        if (attente) Text(VisioRdv.MESSAGE_ATTENTE, Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("visio-attente"))
        Chargeur(r.rencontreId + r.eleveId + version, modele::sessionPerdue, {
            Lecture(client.creneauxRencontre(r.rencontreId, r.eleveId), false, System.currentTimeMillis())
        }) { enseignants, _ ->
            val miens = Rencontres.mesRendezVous(enseignants)
            if (miens.isNotEmpty()) {
                Text("Vos rendez-vous", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
                miens.forEach { (e, c) -> Text(Rencontres.libelleRendezVous(e, c), Modifier.testTag("mien-${c.id}")) }
            }
            if (enseignants.isEmpty()) Text("Aucun enseignant n'a encore proposé de créneau.")
            enseignants.forEach { e ->
                Text(e.nom, style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
                if (e.matieres.isNotBlank()) Text(e.matieres, color = MaterialTheme.colorScheme.onSurfaceVariant)
                val creneaux = Rencontres.visibles(e)
                if (creneaux.isEmpty()) Text("Aucun créneau disponible.")
                creneaux.forEach { c ->
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("creneau-${c.id}"),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(Rencontres.libelleCreneau(c))
                            Text(Rencontres.libelleEtat(c.etat), color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                        if (Rencontres.reserverPossible(c)) {
                            Button(onClick = { action = Action.Reserver(e, c) }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("reserver-${c.id}")) { Text("Réserver") }
                        } else if (Rencontres.annulerPossible(c)) {
                            if (VisioRdv.rejoignable(c, java.time.Instant.now())) {
                                Button(onClick = { rejoindre(c.id) }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("rejoindre-${c.id}")) { Text("Rejoindre") }
                            }
                            OutlinedButton(onClick = { action = Action.Annuler(e, c) }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("annuler-${c.id}")) { Text("Annuler") }
                        }
                    }
                }
            }
        }
    }

    val a = action
    if (a != null) {
        val reserver = a is Action.Reserver
        val (e, c) = when (a) { is Action.Reserver -> a.e to a.c; is Action.Annuler -> a.e to a.c }
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) action = null },
            title = { Text(if (reserver) "Réserver ce rendez-vous ?" else "Annuler ce rendez-vous ?") },
            text = { Text(Rencontres.libelleRendezVous(e, c) + if (reserver) " · pour ${r.elevePrenom}" else "") },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    modifier = Modifier.testTag("rencontre-confirmer"),
                    onClick = {
                        envoi = true
                        portee.launch {
                            erreur = null
                            try {
                                val intention = if (reserver) Rencontres.intentionReserver(c.id, r.eleveId) else Rencontres.intentionAnnuler(c.id)
                                val rdv = modele.cles.executer(intention) { k ->
                                    if (reserver) client.reserverCreneau(c.id, r.eleveId, k) else client.annulerCreneau(c.id, k)
                                }
                                resultat = Rencontres.libelleResultat(rdv)
                            } catch (x: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (x: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(x.message)
                            } catch (x: kotlinx.coroutines.CancellationException) {
                                throw x
                            } catch (x: ErreurApi.HorsLigne) {
                                erreur = Rencontres.MESSAGE_COUPURE
                            } catch (x: Exception) {
                                // « Ce créneau vient d'être pris », « vous avez déjà un rendez-vous à cette heure » : message du serveur.
                                erreur = x.message
                            } finally {
                                envoi = false
                                action = null
                                version++
                            }
                        }
                    },
                ) { Text(if (reserver) "Réserver" else "Annuler le rendez-vous") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { action = null }) { Text("Garder") } },
        )
    }
}
