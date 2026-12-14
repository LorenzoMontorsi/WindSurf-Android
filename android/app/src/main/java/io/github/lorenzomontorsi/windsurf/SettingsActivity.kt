package io.github.lorenzomontorsi.windsurf

import android.os.Bundle
import androidx.appcompat.app.AppCompatActivity
import androidx.preference.PreferenceFragmentCompat

class SettingsActivity : AppCompatActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        title = getString(R.string.settings)
        if (savedInstanceState == null) {
            supportFragmentManager.beginTransaction().replace(android.R.id.content, Fragment()).commit()
        }
    }

    class Fragment : PreferenceFragmentCompat() {
        override fun onCreatePreferences(savedInstanceState: Bundle?, rootKey: String?) {
            setPreferencesFromResource(R.xml.settings, rootKey)
            findPreference<androidx.preference.Preference>("reset_layout")?.setOnPreferenceClickListener {
                Prefs(requireContext()).layoutJson = null
                android.widget.Toast.makeText(requireContext(), R.string.layout_reset_done, android.widget.Toast.LENGTH_SHORT).show()
                true
            }
        }
    }
}
