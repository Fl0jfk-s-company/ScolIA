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
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.core.MODULE_FIN_SEANCE
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FinSeance
import fr.scolia.mobile.core.chargeClasse
import fr.scolia.mobile.core.Formulaires
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.SaisieTravail
import fr.scolia.mobile.core.SeanceCahier
import fr.scolia.mobile.core.donnerTravail
import fr.scolia.mobile.core.renseignerSeance
import fr.scolia.mobile.core.seancesCahier
import kotlinx.coroutines.launch
import java.time.LocalDate

/**
 * Fin de séance du cahier de textes (socle 20, C11) : le professeur dit ce qui a été fait en classe et donne le travail,
 * depuis la liste de ses séances du jour. Chaque envoi est confirmé ; une coupure rejoue la même clé (aucun doublon).
 * Aucune lecture ni écriture ne passe par le cache hors ligne.
 */
@Composable
fun EcranFinSeance(modele: AppModele) {
    val client = modele.client!!
    var jour by remember { mutableStateOf(LocalDate.now()) }
    var version by remember { mutableIntStateOf(0) }
    var ouverte by remember { mutableStateOf<SeanceCahier?>(null) }
    val courante = ouverte
    if (courante != null) {
        EcranSeance(modele, courante, retour = { ouverte = null; version++ })
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Fin de séance")
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            TextButton(onClick = { jour = jour.minusDays(1) }, modifier = Modifier.heightIn(min = 48.dp).testTag("fin-seance-veille")) { Text("‹ Veille") }
            Text(FinSeance.jourLisible(jour.toString()), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 12.dp))
            TextButton(onClick = { jour = jour.plusDays(1) }, modifier = Modifier.heightIn(min = 48.dp).testTag("fin-seance-lendemain")) { Text("Lendemain ›") }
        }
        Chargeur("$jour-$version", modele::sessionPerdue, {
            Lecture(FinSeance.ordonner(client.seancesCahier(jour.toString())), false, System.currentTimeMillis())
        }) { seances, _ ->
            val n = FinSeance.aRenseigner(seances)
            if (n > 0) Text("$n séance${if (n > 1) "s" else ""} à renseigner.", Modifier.testTag("fin-seance-a-renseigner"), color = MaterialTheme.colorScheme.error)
            if (seances.isEmpty()) Text("Aucune séance ce jour-là.", Modifier.testTag("fin-seance-vide"))
            seances.forEach { s ->
                Card(
                    Modifier.fillMaxWidth().heightIn(min = 72.dp).clickable(enabled = FinSeance.saisissable(s), role = Role.Button) { ouverte = s }
                        .testTag("seance-${s.seanceId}"),
                ) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("${FinSeance.creneau(s)} · ${FinSeance.titreSeance(s)}", style = MaterialTheme.typography.titleMedium)
                        Text(FinSeance.etat(s), color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            }
        }
    }
}

private enum class Envoi { CONTENU, TRAVAIL }

@Composable
private fun EcranSeance(modele: AppModele, seance: SeanceCahier, retour: () -> Unit) {
    val client = modele.client!!
    var contenu by remember { mutableStateOf(seance.contenu?.contenu.orEmpty()) }
    var ressources by remember { mutableStateOf(seance.contenu?.ressources.orEmpty()) }
    var travail by remember { mutableStateOf(SaisieTravail(pourLe = "")) }
    var tente by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf<Envoi?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    val aujourdhui = LocalDate.now()

    val erreurContenu = FinSeance.erreurContenu(contenu, ressources)
    val erreurTravail = FinSeance.erreurTravail(travail, aujourdhui, seance.jour)
    // Ce que la classe a déjà le jour d'échéance saisi (socle 11 MB6, MQ-113).
    val echeance = Formulaires.dateIso(travail.pourLe)
    var dejaPrevu by remember { mutableStateOf<String?>(null) }
    androidx.compose.runtime.LaunchedEffect(echeance, resultat) {
        dejaPrevu = null
        val classe = seance.classeId
        if (classe != null && echeance != null) {
            dejaPrevu = try {
                FinSeance.libelleDejaPrevu(client.chargeClasse(classe, echeance))
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                null
            }
        }
    }

    fun lancer(quoi: Envoi) {
        envoi = true
        portee.launch {
            erreur = null
            try {
                resultat = when (quoi) {
                    Envoi.CONTENU -> {
                        val c = FinSeance.corpsContenu(contenu, ressources)
                        modele.cles.executer(FinSeance.intentionContenu(seance.seanceId, c)) { k -> client.renseignerSeance(seance.seanceId, c, k) }
                        FinSeance.RESULTAT_CONTENU
                    }
                    Envoi.TRAVAIL -> {
                        val c = FinSeance.corpsTravail(seance.seanceId, travail)
                        val r = modele.cles.executer(FinSeance.intentionTravail(c)) { k -> client.donnerTravail(c, k) }
                        travail = SaisieTravail()
                        tente = false
                        FinSeance.libelleResultatTravail(r) + " " + FinSeance.libelleCharge(r.charge)
                    }
                }
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: ErreurApi.HorsLigne) {
                erreur = FinSeance.MESSAGE_COUPURE
            } catch (e: Exception) {
                erreur = e.message
            } finally {
                envoi = false
                confirmer = null
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Séances") }
        Titre(FinSeance.titreSeance(seance))
        Text("${FinSeance.jourLisible(seance.jour)} · ${FinSeance.creneau(seance)}")
        val r = resultat
        if (r != null) {
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("fin-seance-resultat")) {
                Text(r, Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
            }
        }
        MessageErreur(erreur)

        Text("Fait en classe", style = MaterialTheme.typography.titleMedium)
        OutlinedTextField(
            contenu, { contenu = it },
            label = { Text("Ce qui a été fait") },
            isError = tente && erreurContenu != null,
            supportingText = { if (tente && erreurContenu != null) Text(erreurContenu) },
            minLines = 3,
            modifier = Modifier.fillMaxWidth().testTag("seance-contenu"),
        )
        OutlinedTextField(
            ressources, { ressources = it },
            label = { Text("Ressources (facultatif)") },
            minLines = 2,
            modifier = Modifier.fillMaxWidth().testTag("seance-ressources"),
        )
        Button(
            onClick = { tente = true; if (erreurContenu == null) confirmer = Envoi.CONTENU },
            enabled = !envoi && FinSeance.modifie(seance, contenu, ressources),
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("seance-enregistrer"),
        ) { Text("Enregistrer le contenu") }

        Text("Travail à donner", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 12.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FinSeance.TYPES.forEach { (code, libelle) ->
                FilterChip(
                    selected = travail.type == code, onClick = { travail = travail.copy(type = code) },
                    label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp).testTag("travail-type-$code"),
                )
            }
        }
        OutlinedTextField(
            travail.titre, { travail = travail.copy(titre = it) }, label = { Text("Titre") },
            modifier = Modifier.fillMaxWidth().testTag("travail-titre"),
        )
        OutlinedTextField(
            travail.consigne, { travail = travail.copy(consigne = it) }, label = { Text("Consigne") }, minLines = 3,
            modifier = Modifier.fillMaxWidth().testTag("travail-consigne"),
        )
        OutlinedTextField(
            travail.pourLe, { travail = travail.copy(pourLe = it) }, label = { Text("Pour le (jj/mm/aaaa)") }, singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("travail-date"),
        )
        dejaPrevu?.let { Text(it, modifier = Modifier.testTag("travail-charge")) }
        OutlinedTextField(
            travail.duree, { travail = travail.copy(duree = it) }, label = { Text("Durée estimée en minutes (facultatif)") }, singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("travail-duree"),
        )
        if (tente && erreurTravail != null) Text(erreurTravail, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("travail-erreur"))
        OutlinedButton(
            onClick = { tente = true; if (erreurTravail == null) confirmer = Envoi.TRAVAIL },
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("travail-donner"),
        ) { Text("Donner ce travail") }
        Text("Le travail à rendre en ligne, les pièces jointes et les variantes se préparent sur le web.", color = MaterialTheme.colorScheme.onSurfaceVariant)
    }

    val q = confirmer
    if (q != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmer = null },
            title = { Text(if (q == Envoi.CONTENU) "Enregistrer le contenu ?" else "Donner ce travail ?") },
            text = {
                Text(
                    if (q == Envoi.CONTENU) "Le contenu de la séance sera visible des familles et des élèves dans le cahier de textes."
                    else "« ${FinSeance.net(travail.titre)} » sera visible des familles et des élèves de ${seance.classe.ifBlank { "la classe" }}.",
                )
            },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("fin-seance-confirmer"), onClick = { lancer(q) }) { Text("Envoyer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = null }) { Text("Annuler") } },
        )
    }
}

/** Écran du module (registre). */
val ecranFinSeance = EcranDeclare(MODULE_FIN_SEANCE) { m, _, _ -> EcranFinSeance(m) }
