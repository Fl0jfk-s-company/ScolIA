package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.MODULE_MA_DISCIPLINE
import fr.scolia.mobile.core.MaDiscipline
import fr.scolia.mobile.core.PunitionFamille
import fr.scolia.mobile.core.contesterPunition
import kotlinx.coroutines.launch
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.DisciplineFamille
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_DISCIPLINE_FAMILLE
import fr.scolia.mobile.core.proceduresFamille
import fr.scolia.mobile.core.punitionsFamille
import fr.scolia.mobile.core.suivisFamille

/**
 * Vie scolaire de l'enfant (socle 20), en lecture seule : punitions et retenues, procédures disciplinaires, suivis
 * éducatifs. Contester une punition se fait ici ; observations et signatures sur le web. Rien en cache hors ligne.
 */
@Composable
fun EcranDisciplineFamille(modele: AppModele) {
    val client = modele.client!!
    var recharges by remember { mutableIntStateOf(0) }
    var info by remember { mutableStateOf<String?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Vie scolaire de l'enfant")
        AvecEnfants(modele) { enfant ->
            if (!DisciplineFamille.peutLire(enfant)) {
                Text(DisciplineFamille.SANS_DROIT, Modifier.testTag("discipline-sans-droit"))
                return@AvecEnfants
            }
            Titre("Punitions et retenues")
            info?.let { Text(it, Modifier.testTag("contestation-info")) }
            Chargeur("punitions-${enfant.id}#$recharges", modele::sessionPerdue, {
                Lecture(DisciplineFamille.ordonnerPunitions(client.punitionsFamille(enfant.id)), false, System.currentTimeMillis())
            }) { l, _ ->
                if (l.isEmpty()) Text("Aucune punition pour ${enfant.prenom}.", Modifier.testTag("punitions-vide"))
                l.forEach { p ->
                    Ligne(p.typeLibelle, DisciplineFamille.detailPunition(p), modifier = Modifier.testTag("punition-${p.id}"))
                    DisciplineFamille.complementsPunition(p).forEach { Detail(it) }
                    if (p.contestationEnCours) Detail(DisciplineFamille.CONTESTATION_EN_COURS)
                    if (p.contestable) BoutonContester(modele, p) { info = it; recharges++ }
                    HorizontalDivider()
                }
            }

            SectionFaitsFamille(modele, enfant)

            Titre("Procédures disciplinaires")
            Chargeur("procedures-${enfant.id}", modele::sessionPerdue, {
                Lecture(client.proceduresFamille(enfant.id), false, System.currentTimeMillis())
            }) { l, _ ->
                if (l.isEmpty()) Text("Aucune procédure pour ${enfant.prenom}.", Modifier.testTag("procedures-vide"))
                l.forEach { p ->
                    Ligne("Procédure disciplinaire", DisciplineFamille.detailProcedure(p), modifier = Modifier.testTag("procedure-${p.id}"))
                    DisciplineFamille.complementsProcedure(p).forEach { Detail(it) }
                    HorizontalDivider()
                }
            }

            Titre("Suivis éducatifs")
            Chargeur("suivis-${enfant.id}", modele::sessionPerdue, {
                Lecture(DisciplineFamille.ordonnerSuivis(client.suivisFamille(enfant.id)), false, System.currentTimeMillis())
            }) { l, _ ->
                if (l.isEmpty()) Text("Aucun suivi pour ${enfant.prenom}.", Modifier.testTag("suivis-vide"))
                l.forEach { s ->
                    Ligne(DisciplineFamille.lisible(s.motif), DisciplineFamille.detailSuivi(s), modifier = Modifier.testTag("suivi-${s.numero}"))
                    s.entrees.forEach { Detail(DisciplineFamille.ligneEntree(it)) }
                    HorizontalDivider()
                }
            }
            Text(DisciplineFamille.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

@Composable
private fun Detail(texte: String) {
    Text(texte, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

/** Écran du module (registre). */
val ecranDisciplineFamille = EcranDeclare(MODULE_DISCIPLINE_FAMILLE) { m, _, _ -> EcranDisciplineFamille(m) }

/** Contestation écrite d'une punition : saisie puis confirmation ; le serveur juge le délai et le droit. */
@Composable
private fun BoutonContester(modele: AppModele, p: PunitionFamille, envoyee: (String) -> Unit) {
    var ouvert by remember(p.id) { mutableStateOf(false) }
    var texte by remember(p.id) { mutableStateOf("") }
    var confirmer by remember(p.id) { mutableStateOf(false) }
    var envoi by remember(p.id) { mutableStateOf(false) }
    var erreur by remember(p.id) { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    OutlinedButton(onClick = { ouvert = true; confirmer = false; erreur = null }, modifier = Modifier.heightIn(min = 48.dp).testTag("contester-${p.id}")) { Text("Contester") }
    if (!ouvert) return
    val corps = DisciplineFamille.contestation(texte)
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!envoi) ouvert = false },
        title = { Text("Contester : ${p.typeLibelle}") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (confirmer) {
                    Text(DisciplineFamille.QUESTION_CONTESTER)
                } else {
                    OutlinedTextField(texte, { texte = it.take(DisciplineFamille.MAX_CONTESTATION) }, label = { Text("Vos raisons") }, modifier = Modifier.fillMaxWidth().testTag("contester-texte"))
                }
                erreur?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = {
            TextButton(
                enabled = !envoi && corps != null,
                modifier = Modifier.testTag("contester-confirmer"),
                onClick = {
                    if (!confirmer) {
                        confirmer = true
                        return@TextButton
                    }
                    val b = corps ?: return@TextButton
                    envoi = true
                    erreur = null
                    portee.launch {
                        try {
                            val c = modele.cles.executer(DisciplineFamille.intentionContester(p.id, b), "contester:${p.id}:") { k -> modele.client!!.contesterPunition(p.id, b, k) }
                            ouvert = false
                            envoyee(DisciplineFamille.infoContestation(c))
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: ErreurApi.HorsLigne) {
                            erreur = DisciplineFamille.MESSAGE_COUPURE
                        } catch (e: Exception) {
                            erreur = e.message ?: "L'envoi a échoué."
                        } finally {
                            envoi = false
                        }
                    }
                },
            ) { Text(if (confirmer) "Envoyer" else "Continuer") }
        },
        dismissButton = { TextButton(enabled = !envoi, onClick = { if (confirmer) confirmer = false else ouvert = false }) { Text(if (confirmer) "Retour" else "Annuler") } },
    )
}

/** Ma discipline (élève) : les procédures adressées à l'élève, seule donnée que le serveur lui sert. */
@Composable
private fun EcranMaDiscipline(modele: AppModele, eleveId: String?) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Ma discipline")
        Text(MaDiscipline.PERIMETRE, style = MaterialTheme.typography.bodyMedium)
        if (eleveId == null) {
            Text("Compte élève non lié.")
            return@Column
        }
        Chargeur("mes-procedures-$eleveId", modele::sessionPerdue, {
            Lecture(modele.client!!.proceduresFamille(eleveId), false, System.currentTimeMillis())
        }) { l, _ ->
            if (l.isEmpty()) Text(MaDiscipline.VIDE, Modifier.testTag("ma-discipline-vide"))
            l.forEach { p ->
                Ligne("Procédure disciplinaire", DisciplineFamille.detailProcedure(p), modifier = Modifier.testTag("procedure-${p.id}"))
                DisciplineFamille.complementsProcedure(p).forEach { Detail(it) }
                HorizontalDivider()
            }
        }
    }
}

val ecranMaDiscipline = EcranDeclare(MODULE_MA_DISCIPLINE) { m, c, _ -> EcranMaDiscipline(m, c.me.eleveId) }
