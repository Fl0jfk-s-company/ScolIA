package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.BulletinsScolaires
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_BULLETINS
import fr.scolia.mobile.core.bulletinsEleve
import fr.scolia.mobile.core.detailBulletin

/**
 * Bulletins scolaires de l'enfant (socle 23), en lecture seule : les versions publiées, puis le bulletin figé (moyennes,
 * appréciations, avis du conseil). Le PDF et la demande d'explication se font sur le web. Rien en cache hors ligne.
 */
@Composable
fun EcranBulletins(modele: AppModele) {
    val client = modele.client!!
    var ouvert by rememberSaveable { mutableStateOf<String?>(null) }
    val id = ouvert
    if (id != null) {
        DetailBulletinEcran(modele, id) { ouvert = null }
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Bulletins")
        AvecEnfants(modele) { enfant ->
            Chargeur("bulletins-${enfant.id}", modele::sessionPerdue, {
                Lecture(BulletinsScolaires.ordonner(client.bulletinsEleve(enfant.id)), false, System.currentTimeMillis())
            }) { bulletins, _ ->
                if (bulletins.isEmpty()) Text("Aucun bulletin publié pour ${enfant.prenom}.", Modifier.testTag("bulletins-vide"))
                bulletins.forEach { b ->
                    Ligne(
                        BulletinsScolaires.titre(b), BulletinsScolaires.detail(b),
                        modifier = Modifier.clickable { ouvert = b.id }.testTag("bulletin-${b.id}"),
                    )
                    HorizontalDivider()
                }
            }
        }
        Text(BulletinsScolaires.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun DetailBulletinEcran(modele: AppModele, id: String, retour: () -> Unit) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(retour, Modifier.testTag("bulletin-retour")) { Text("Retour aux bulletins") }
        Chargeur("bulletin-detail-$id", modele::sessionPerdue, {
            Lecture(client.detailBulletin(id), false, System.currentTimeMillis())
        }) { d, _ ->
            Titre("${d.contenu.periodeLibelle} · ${d.contenu.elevePrenom}")
            Text(d.contenu.classe, color = MaterialTheme.colorScheme.onSurfaceVariant)
            BulletinsScolaires.synthese(d.contenu).forEach { Text(it, Modifier.testTag("bulletin-synthese")) }
            d.contenu.lignes.forEach { l ->
                Ligne(l.matiere, BulletinsScolaires.ligne(l), modifier = Modifier.testTag("bulletin-ligne"))
                l.appreciation?.trim()?.takeIf { it.isNotEmpty() }?.let {
                    Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                HorizontalDivider()
            }
        }
        Text(BulletinsScolaires.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Écran du module (registre). */
val ecranBulletins = EcranDeclare(MODULE_BULLETINS) { m, _, _ -> EcranBulletins(m) }
