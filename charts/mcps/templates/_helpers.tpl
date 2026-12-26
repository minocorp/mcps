{{- define "mcps.name" -}}
mcps
{{- end -}}

{{- define "mcps.labels" -}}
app.kubernetes.io/name: {{ include "mcps.name" . }}
app.kubernetes.io/instance: {{ .Release.Name }}
{{- end -}}
